//! Keeps results, logs and the last seen commit under `.git/touchstone-ci`.
//!
//! ```text
//! lock                    held while a process tests commits
//! records.lock            held for a moment while runs are started or deleted
//! local.toml              written by the user, see the module `local`
//! last-seen.toml          branch name = commit up to which everything was tested
//! history.jsonl           steps of all finished tests, see the module `history`
//! runs/<commit>/result.toml
//! runs/<commit>/log.txt   log-2.txt and so on for further images
//! runs/<commit>/artifacts the same
//! work/<commit>           exported files of a commit under test
//! ```

mod history;
mod log;

pub use history::HistoryEntry;
pub use log::{RunLog, StepOutput};

use crate::config::MAX_IMAGES;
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
    /// Only for steps whose files did not change.
    Skipped,
    /// The steps could not be run, for example because docker refused the container.
    Error,
}

impl Status {
    /// One status for several. A failed test is certain and is not hidden by a docker problem.
    pub fn overall(statuses: impl Iterator<Item = Self>) -> Self {
        let statuses: Vec<_> = statuses.collect();
        let by_importance = [Self::Interrupted, Self::Failed, Self::TimedOut, Self::Error];
        by_importance.into_iter().find(|status| statuses.contains(status)).unwrap_or(Self::Passed)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::TimedOut => "timed out",
            Self::Interrupted => "interrupted",
            Self::Skipped => "skipped",
            Self::Error => "error",
        }
    }

    /// Whether the steps after this one can go on.
    pub fn is_fine(self) -> bool {
        matches!(self, Self::Passed | Self::Skipped)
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
    /// Empty in results that were written before there could be several images.
    #[serde(default)]
    pub images: Vec<ImageRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImageRecord {
    pub image: String,
    pub status: Status,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The part of a run that happened in one image.
pub struct JobRecord {
    pub image: ImageRecord,
    pub steps: Vec<StepRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StepRecord {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
}

impl RunRecord {
    pub fn has_several_images(&self) -> bool {
        self.images.len() > 1
    }

    fn started_now(commit: &CommitId, subject: String) -> Self {
        Self {
            commit: commit.clone(),
            subject,
            status: Status::Running,
            started_at_unix_ms: unix_now_ms(),
            duration_ms: 0,
            error: None,
            steps: Vec::new(),
            images: Vec::new(),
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

    /// Starts the record of a commit and deletes everything of an earlier run.
    pub fn begin_run(&self, commit: &CommitId, subject: String) -> Result<RunRecord> {
        let record = RunRecord::started_now(commit, subject);
        let _no_pruning = self.lock_records()?;
        remove_dir_if_present(&self.run_dir(commit))?;
        fs::create_dir_all(self.run_dir(commit))?;
        self.save(&record)?;
        Ok(record)
    }

    /// `index` is the position of the image in the step file.
    pub fn create_log(
        &self,
        commit: &CommitId,
        index: usize,
        bytes: u64,
        output: StepOutput,
    ) -> Result<RunLog> {
        RunLog::create(&self.run_dir(commit).join(numbered("log", index, ".txt")), bytes, output)
    }

    /// Keeps the result and, if the tests gave a verdict, a line in the history.
    pub fn finish_run(&self, record: &RunRecord) -> Result<()> {
        self.save(record)?;
        if record.status.is_final() { self.append_history(record) } else { Ok(()) }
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

    /// The logs that exist so far, one for each image.
    pub fn log_paths(&self, commit: &CommitId) -> Vec<PathBuf> {
        let paths = (0..).map(|index| self.run_dir(commit).join(numbered("log", index, ".txt")));
        paths.take(MAX_IMAGES).filter(|path| path.exists()).collect()
    }

    pub fn artifacts_dir(&self, commit: &CommitId, index: usize) -> PathBuf {
        self.run_dir(commit).join(numbered("artifacts", index, ""))
    }

    /// An empty directory for the files of one commit, removed when the value is dropped.
    pub fn create_work_dir(&self, commit: &CommitId) -> Result<WorkDir> {
        let path = self.work_dir().join(commit.as_str());
        remove_dir_if_present(&path)?;
        fs::create_dir_all(&path)?;
        Ok(WorkDir { path })
    }

    pub fn last_seen(&self, branch: &str) -> Result<Option<CommitId>> {
        Ok(self.all_last_seen()?.remove(branch))
    }

    pub fn set_last_seen(&self, branch: &str, commit: &CommitId) -> Result<()> {
        // Several branches share the file, and each is watched by its own thread.
        let _no_other_branch = self.lock_records()?;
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

    /// A place for files on their way out of the container of the image at `index`.
    pub fn archive(&self, index: usize) -> PathBuf {
        self.path.join(numbered("artifacts", index, ".tar"))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // If this fails, the next run removes the directory or reports why it cannot.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The first image has no number, so a step file with one image has plain names.
fn numbered(name: &str, index: usize, extension: &str) -> String {
    match index {
        0 => format!("{name}{extension}"),
        _ => format!("{name}-{}{extension}", index + 1),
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
