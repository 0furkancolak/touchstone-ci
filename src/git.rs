//! Reads commits from a local repository. Never writes to its working tree, index or refs.

#[cfg(windows)]
use crate::git_modes;
use crate::process::{self, Ending, Supervision};
use crate::resolved_path;
use crate::stop::StopFlag;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const QUERY_TIMEOUT: Duration = Duration::from_secs(60);
const EXPORT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const SHORT_ID_LENGTH: usize = 10;
const SHA1_HEX_LENGTH: usize = 40;
const SHA256_HEX_LENGTH: usize = 64;

/// Set when git starts a program from a hook; they would redirect our commands.
const INHERITED_VARIABLES: [&str; 6] =
    ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY"];

/// User settings that would start a daemon, leave files out or write next to the user's index.
const EXPORT_SETTINGS: [&str; 4] =
    ["core.fsmonitor=false", "core.sparseCheckout=false", "index.sparse=false", "core.splitIndex=false"];

/// Git for Windows changes line ends unless it is told not to, but the files are for Linux.
#[cfg(windows)]
const PLATFORM_EXPORT_SETTINGS: [&str; 4] =
    ["core.autocrlf=false", "core.eol=lf", "core.longPaths=true", git_modes::LINKS_AS_FILES];
#[cfg(unix)]
const PLATFORM_EXPORT_SETTINGS: [&str; 0] = [];

/// A full commit id. Always hexadecimal, so it is safe as a file name and as an argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CommitId(String);

impl CommitId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn short(&self) -> &str {
        &self.0[..SHORT_ID_LENGTH]
    }
}

impl TryFrom<String> for CommitId {
    type Error = anyhow::Error;

    fn try_from(text: String) -> Result<Self> {
        let is_full_length = matches!(text.len(), SHA1_HEX_LENGTH | SHA256_HEX_LENGTH);
        ensure!(is_full_length && text.bytes().all(|b| b.is_ascii_hexdigit()), "`{text}` is not a commit id");
        Ok(Self(text))
    }
}

impl From<CommitId> for String {
    fn from(commit: CommitId) -> Self {
        commit.0
    }
}

impl fmt::Display for CommitId {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub struct Repository {
    path: PathBuf,
    git_dir: PathBuf,
}

impl Repository {
    pub fn open(path: &Path) -> Result<Self> {
        let mut command = git(path);
        command.args(["rev-parse", "--path-format=absolute", "--git-common-dir"]);
        let git_dir =
            query(command).with_context(|| format!("cannot open the repository {}", path.display()))?;
        let git_dir = resolved_path::resolve(Path::new(git_dir.trim_end_matches('\n')))?;
        Ok(Self { path: path.to_owned(), git_dir })
    }

    /// The `.git` directory, shared by all worktrees.
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    pub fn current_branch(&self) -> Result<String> {
        let mut command = git(&self.path);
        command.args(["symbolic-ref", "--short", "HEAD"]);
        let branch = query(command).context("no branch is checked out, give one with --branch")?;
        Ok(branch.trim().to_owned())
    }

    pub fn branch_tip(&self, branch: &str) -> Result<Option<CommitId>> {
        self.find_commit(&format!("refs/heads/{branch}"))
    }

    /// `None` if `revision` does not name a commit.
    pub fn find_commit(&self, revision: &str) -> Result<Option<CommitId>> {
        let mut command = git(&self.path);
        command.args(["rev-parse", "--verify", "--quiet", "--end-of-options"]);
        command.arg(format!("{revision}^{{commit}}"));
        let output = process::capture(command, &query_supervision(&StopFlag::never()))?;
        match output.ending {
            Ending::Exited(status) if status.success() => {
                parse_commit(&String::from_utf8_lossy(&output.stdout)).map(Some)
            }
            _ => {
                let message = String::from_utf8_lossy(&output.stderr);
                ensure!(message.trim().is_empty(), "git cannot read `{revision}`: {}", message.trim());
                Ok(None)
            }
        }
    }

    /// Commits reachable from `tip` but not from `seen`, oldest first.
    pub fn new_commits(&self, seen: &CommitId, tip: &CommitId) -> Result<Vec<CommitId>> {
        let mut command = git(&self.path);
        command.args(["rev-list", "--topo-order", "--reverse", tip.as_str(), "--not", seen.as_str()]);
        query(command)?.lines().map(parse_commit).collect()
    }

    /// Old commits can hold any encoding, so bytes that are not UTF-8 are replaced.
    pub fn subject(&self, commit: &CommitId) -> Result<String> {
        let mut command = git(&self.path);
        command.args(["log", "--max-count=1", "--no-show-signature", "--encoding=UTF-8", "--format=%s"]);
        command.arg(commit.as_str());
        let subject = process::run_captured(command, &query_supervision(&StopFlag::never()))?;
        Ok(String::from_utf8_lossy(&subject).trim().to_owned())
    }

    /// Files that differ from the first parent, or all files of a commit without a parent.
    pub fn changed_files(&self, commit: &CommitId) -> Result<Vec<String>> {
        let mut command = git(&self.path);
        command.args(["diff-tree", "-r", "-z", "--root", "--no-commit-id", "--name-only", "--no-renames"]);
        command.args(["--diff-merges=first-parent", commit.as_str()]);
        let output = process::run_captured(command, &query_supervision(&StopFlag::never()))?;
        let names = output.split(|byte| *byte == 0).filter(|name| !name.is_empty());
        Ok(names.map(|name| String::from_utf8_lossy(name).into_owned()).collect())
    }

    /// Writes the files of `commit` to the new directory `target`, using `index` as a scratch index.
    /// Unlike `git archive`, this does not leave out files marked `export-ignore`.
    pub fn export(&self, commit: &CommitId, target: &Path, index: &Path, stop: &StopFlag) -> Result<()> {
        fs::create_dir(target).with_context(|| format!("cannot create {}", target.display()))?;
        let supervision = Supervision { timeout: EXPORT_TIMEOUT, stop };
        for arguments in [["read-tree", commit.as_str()], ["checkout-index", "--all"]] {
            process::run_captured(self.export_command(target, index, &arguments), &supervision)
                .with_context(|| format!("cannot export commit {}", commit.short()))?;
        }
        #[cfg(windows)]
        git_modes::write_listing(
            self.export_command(target, index, &git_modes::LISTING_ARGUMENTS),
            target,
            &supervision,
        )?;
        Ok(())
    }

    fn export_command(&self, target: &Path, index: &Path, arguments: &[&str]) -> Command {
        let mut command = git(target);
        for setting in EXPORT_SETTINGS.iter().chain(&PLATFORM_EXPORT_SETTINGS) {
            command.args(["-c", setting]);
        }
        command.args(arguments);
        command.env("GIT_DIR", &self.git_dir).env("GIT_WORK_TREE", target).env("GIT_INDEX_FILE", index);
        command
    }
}

fn git(directory: &Path) -> Command {
    let mut command = Command::new("git");
    command.current_dir(directory);
    for variable in INHERITED_VARIABLES {
        command.env_remove(variable);
    }
    command
}

fn query(command: Command) -> Result<String> {
    let output = process::run_captured(command, &query_supervision(&StopFlag::never()))?;
    String::from_utf8(output).context("git printed text that is not UTF-8")
}

fn query_supervision(stop: &StopFlag) -> Supervision<'_> {
    Supervision { timeout: QUERY_TIMEOUT, stop }
}

fn parse_commit(line: &str) -> Result<CommitId> {
    CommitId::try_from(line.trim().to_owned())
}

#[cfg(test)]
mod tests;
