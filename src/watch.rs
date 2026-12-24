//! Finds the commits that arrived on a branch and hands them to the pipeline in order.

use crate::container::ContainerRunner;
use crate::git::CommitId;
use crate::pipeline::Pipeline;
use crate::report;
use crate::store::Status;
use anyhow::Result;
use std::time::Duration;

pub struct Watcher<'a, R> {
    pub pipeline: Pipeline<'a, R>,
    pub branch: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchState {
    Present,
    Missing,
}

impl<R: ContainerRunner> Watcher<'_, R> {
    /// Returns when the stop flag is raised.
    pub fn run(&self, interval: Duration) -> Result<()> {
        let stop = self.pipeline.stop;
        let mut previous = BranchState::Present;
        while !stop.is_raised() {
            let state = self.poll()?;
            if state == BranchState::Missing && previous == BranchState::Present {
                report::warn(&format!("branch `{}` does not exist now, waiting for it", self.branch));
            }
            previous = state;
            stop.sleep(interval);
        }
        Ok(())
    }

    /// Looks at the branch once and tests everything that is new on it.
    pub fn poll(&self) -> Result<BranchState> {
        let Some(tip) = self.pipeline.repository.branch_tip(&self.branch)? else {
            return Ok(BranchState::Missing);
        };
        match self.pipeline.store.last_seen(&self.branch)? {
            None => self.remember(&tip)?,
            Some(seen) if seen == tip => {}
            Some(seen) => self.test_new_commits(&seen, &tip)?,
        }
        Ok(BranchState::Present)
    }

    /// The branch position moves only after the whole batch, so an interrupted batch continues
    /// on the next start and skips the commits that already have a result.
    fn test_new_commits(&self, seen: &CommitId, tip: &CommitId) -> Result<()> {
        for commit in self.commits_since(seen, tip)? {
            if self.pipeline.stop.is_raised() {
                return Ok(());
            }
            if self.pipeline.store.has_final_result(&commit) {
                continue;
            }
            if self.test_unless_deleted(&commit)? == Some(Status::Interrupted) {
                return Ok(());
            }
        }
        self.remember(tip)
    }

    fn commits_since(&self, seen: &CommitId, tip: &CommitId) -> Result<Vec<CommitId>> {
        if self.exists(seen)? {
            return self.pipeline.repository.new_commits(seen, tip);
        }
        report::warn(&format!(
            "the last seen commit {} was deleted from the repository, only the tip of `{}` is tested",
            seen.short(),
            self.branch
        ));
        Ok(vec![tip.clone()])
    }

    /// `None` if the commit was deleted while it waited for its turn, as `git gc` does after a reset.
    fn test_unless_deleted(&self, commit: &CommitId) -> Result<Option<Status>> {
        match self.pipeline.test_commit(commit) {
            Ok(record) => Ok(Some(record.status)),
            // Looked up only after the failure, because the commit can vanish at any moment before it.
            Err(_) if !self.exists(commit)? => {
                report::warn(&format!("commit {} was deleted before its test, skipped", commit.short()));
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn exists(&self, commit: &CommitId) -> Result<bool> {
        Ok(self.pipeline.repository.find_commit(commit.as_str())?.is_some())
    }

    fn remember(&self, tip: &CommitId) -> Result<()> {
        self.pipeline.store.set_last_seen(&self.branch, tip)
    }
}

#[cfg(test)]
mod tests;
