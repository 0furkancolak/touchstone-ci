//! Keeps results, logs and the last seen commit under `.git/touchstone-ci`.
//!
//! ```text
//! lock                    held while a process tests commits
//! records.lock            held for a moment while runs are started or deleted
//! local.toml              written by the user, see the module `local`
//! last-seen.toml          branch name = commit up to which everything was tested
//! runs/<commit>/result.toml
//! runs/<commit>/log.txt
//! work/                   exported files of the commit under test
//! ```

mod log;

pub use log::{RunLog, StepOutput};

use crate::git::{CommitId, Repository};
use anyhow::{Context, Result, bail, ensure};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DIRECTORY: &str = "touchstone-ci";
const MIN_PREFIX_LENGTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Running,
    Passed,
    Failed,
    TimedOut,
    Interrupted,
    /// The steps could not be run, for example because docker refused the container.
    Error,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::TimedOut => "timed out",
            Self::Interrupted => "interrupted",
            Self::Error => "error",
        }
    }

    /// Whether the commit needs no further test when watching resumes.
    fn is_final(self) -> bool {
        matches!(self, Self::Passed | Self::Failed | Self::TimedOut)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunRecord {
    pub commit: CommitId,
    pub subject: String,
    pub status: Status,
    pub started_at_unix_ms: u64,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub steps: Vec<StepRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StepRecord {
    pub name: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
}

impl RunRecord {
    fn started_now(commit: &CommitId, subject: String) -> Self {
        Self {
            commit: commit.clone(),
            subject,
            status: Status::Running,
            started_at_unix_ms: unix_now_ms(),
            duration_ms: 0,
            error: None,
            steps: Vec::new(),
        }
    }
}

pub fn unix_now_ms() -> u64 {
    // A clock before 1970 only makes the displayed age wrong.
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, milliseconds)
}

pub fn milliseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PruneMode {
    DryRun,
    Delete,
}

pub struct StoredRun {
    pub commit: CommitId,
    pub record: Result<RunRecord>,
}

pub struct Store {
    root: PathBuf,
}

/// Proof that no other touchstone-ci is testing commits of the same repository.
pub struct StoreLock {
    _file: File,
}

impl Store {
    pub fn of(repository: &Repository) -> Self {
        Self { root: repository.git_dir().join(DIRECTORY) }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn lock(&self) -> Result<StoreLock> {
        fs::create_dir_all(self.runs_dir())
            .with_context(|| format!("cannot create {}", self.root.display()))?;
        let file = File::create(self.root.join("lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(StoreLock { _file: file }),
            Err(TryLockError::WouldBlock) => {
                bail!("another touchstone-ci is already testing this repository")
            }
            Err(TryLockError::Error(error)) => Err(error).context("cannot lock the state directory"),
        }
    }

    /// Corrects what a killed process left behind. The lock shows that it is really gone.
    pub fn recover(&self, _lock: &StoreLock) -> Result<()> {
        remove_dir_if_present(&self.work_dir())?;
        for mut record in self.runs()?.into_iter().flatten() {
            if record.status == Status::Running {
                record.status = Status::Interrupted;
                self.save(&record)?;
            }
        }
        Ok(())
    }

    /// Starts the record and the log of a commit, replacing those of an earlier run.
    pub fn begin_run(
        &self,
        commit: &CommitId,
        subject: String,
        log_bytes: u64,
        output: StepOutput,
    ) -> Result<(RunRecord, RunLog)> {
        let record = RunRecord::started_now(commit, subject);
        {
            let _no_pruning = self.lock_records()?;
            fs::create_dir_all(self.run_dir(commit))?;
            self.save(&record)?;
        }
        let log = RunLog::create(&self.log_path(commit), log_bytes, output)?;
        Ok((record, log))
    }

    pub fn save(&self, record: &RunRecord) -> Result<()> {
        write_toml(&self.result_path(&record.commit), record)
    }

    /// All runs, newest first. A damaged result does not hide the others.
    pub fn runs(&self) -> Result<Vec<Result<RunRecord>>> {
        Ok(self.stored_runs()?.into_iter().map(|run| run.record).collect())
    }

    /// `None` if the commit was never tested.
    pub fn run(&self, commit: &CommitId) -> Result<Option<RunRecord>> {
        let path = self.result_path(commit);
        if path.exists() { read_toml(&path).map(Some) } else { Ok(None) }
    }

    /// Deletes all finished runs except the newest `keep` and returns them, or only returns them.
    /// Works beside a `watch`: a run in progress is neither counted nor touched.
    pub fn prune(&self, keep: usize, mode: PruneMode) -> Result<Vec<StoredRun>> {
        if !self.runs_dir().exists() {
            return Ok(Vec::new());
        }
        let _no_new_runs = self.lock_records()?;
        let mut runs = self.stored_runs()?;
        runs.retain(|run| !run.record.as_ref().is_ok_and(|record| record.status == Status::Running));
        let old_runs = runs.split_off(keep.min(runs.len()));
        if mode == PruneMode::Delete {
            for run in &old_runs {
                remove_dir_if_present(&self.run_dir(&run.commit))?;
            }
        }
        Ok(old_runs)
    }

    /// Newest first. Damaged results have no time and count as the oldest.
    fn stored_runs(&self) -> Result<Vec<StoredRun>> {
        let read = |commit| StoredRun { record: read_toml(&self.result_path(&commit)), commit };
        let mut runs: Vec<_> = self.tested_commits()?.into_iter().map(read).collect();
        runs.sort_by_key(|run| Reverse(run.record.as_ref().map_or(0, |record| record.started_at_unix_ms)));
        Ok(runs)
    }

    fn lock_records(&self) -> Result<File> {
        let file = File::create(self.root.join("records.lock"))?;
        file.lock().context("cannot lock the records")?;
        Ok(file)
    }

    pub fn has_final_result(&self, commit: &CommitId) -> bool {
        read_toml::<RunRecord>(&self.result_path(commit)).is_ok_and(|record| record.status.is_final())
    }

    /// Finds a run by the start of its commit id, also when git no longer has the commit.
    pub fn find_run(&self, prefix: &str) -> Result<Option<CommitId>> {
        if prefix.len() < MIN_PREFIX_LENGTH {
            return Ok(None);
        }
        let mut matches = self.tested_commits()?;
        matches.retain(|commit| commit.as_str().starts_with(prefix));
        ensure!(matches.len() <= 1, "`{prefix}` matches more than one run");
        Ok(matches.pop())
    }

    pub fn log_path(&self, commit: &CommitId) -> PathBuf {
        self.run_dir(commit).join("log.txt")
    }

    /// An empty directory for the files of one commit, removed when the value is dropped.
    pub fn create_work_dir(&self) -> Result<WorkDir> {
        let path = self.work_dir();
        remove_dir_if_present(&path)?;
        fs::create_dir(&path)?;
        Ok(WorkDir { path })
    }

    pub fn last_seen(&self, branch: &str) -> Result<Option<CommitId>> {
        Ok(self.all_last_seen()?.remove(branch))
    }

    pub fn set_last_seen(&self, branch: &str, commit: &CommitId) -> Result<()> {
        let mut last_seen = self.all_last_seen()?;
        last_seen.insert(branch.to_owned(), commit.clone());
        write_toml(&self.last_seen_path(), &last_seen)
    }

    fn all_last_seen(&self) -> Result<BTreeMap<String, CommitId>> {
        let path = self.last_seen_path();
        if path.exists() { read_toml(&path) } else { Ok(BTreeMap::new()) }
    }

    fn tested_commits(&self) -> Result<Vec<CommitId>> {
        let entries = match fs::read_dir(self.runs_dir()) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut commits = Vec::new();
        for entry in entries {
            let name = entry?.file_name().to_string_lossy().into_owned();
            // Anything else, such as macOS's .DS_Store, is not ours.
            commits.extend(CommitId::try_from(name));
        }
        Ok(commits)
    }

    fn runs_dir(&self) -> PathBuf {
        self.root.join("runs")
    }

    fn run_dir(&self, commit: &CommitId) -> PathBuf {
        self.runs_dir().join(commit.as_str())
    }

    fn result_path(&self, commit: &CommitId) -> PathBuf {
        self.run_dir(commit).join("result.toml")
    }

    fn last_seen_path(&self) -> PathBuf {
        self.root.join("last-seen.toml")
    }

    fn work_dir(&self) -> PathBuf {
        self.root.join("work")
    }
}

pub struct WorkDir {
    path: PathBuf,
}

impl WorkDir {
    pub fn source(&self) -> PathBuf {
        self.path.join("source")
    }

    pub fn index(&self) -> PathBuf {
        self.path.join("index")
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // If this fails, the next run removes the directory or reports why it cannot.
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn remove_dir_if_present(path: &Path) -> Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("damaged file {}", path.display()))
}

/// Replaces the file in one move, so that a crash never leaves half of it.
fn write_toml<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let unfinished = path.with_extension("toml.new");
    fs::write(&unfinished, toml::to_string(value)?)
        .and_then(|()| fs::rename(&unfinished, path))
        .with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests;
