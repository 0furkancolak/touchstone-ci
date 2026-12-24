//! Finds the commits that arrived on the watched branches and hands them over in order.

use crate::container::ContainerRunner;
use crate::git::CommitId;
use crate::report;
use crate::tester::Tester;
use anyhow::Result;
use std::time::Duration;

pub struct Watcher<'a, R> {
    pub tester: Tester<'a, R>,
    pub branches: Vec<String>,
    pub backlog: Backlog,
}

/// What to do when several commits arrive at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backlog {
    TestAll,
    TestNewest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchState {
    Present,
    Missing,
}

impl<R: ContainerRunner> Watcher<'_, R> {
    /// Returns when the stop flag is raised.
    pub fn run(&self, interval: Duration) -> Result<()> {
        let stop = self.tester.pipeline.stop;
        let mut previous = vec![BranchState::Present; self.branches.len()];
        while !stop.is_raised() {
            for (branch, previous) in self.branches.iter().zip(&mut previous) {
                let state = self.poll(branch)?;
                if state == BranchState::Missing && *previous == BranchState::Present {
                    report::warn(&format!("branch `{branch}` does not exist now, waiting for it"));
                }
                *previous = state;
            }
            stop.sleep(interval);
        }
        Ok(())
    }

    /// Looks at a branch once and tests everything that is new on it.
    pub fn poll(&self, branch: &str) -> Result<BranchState> {
        let Some(tip) = self.tester.pipeline.repository.branch_tip(branch)? else {
            return Ok(BranchState::Missing);
        };
        match self.tester.pipeline.store.last_seen(branch)? {
            None => self.remember(branch, &tip)?,
            Some(seen) if seen == tip => {}
            Some(seen) => self.test_new_commits(branch, &seen, &tip)?,
        }
        Ok(BranchState::Present)
    }

    /// The branch position moves only after the whole batch, so an interrupted batch continues
    /// on the next start and skips the commits that already have a result.
    fn test_new_commits(&self, branch: &str, seen: &CommitId, tip: &CommitId) -> Result<()> {
        let mut commits = self.commits_since(branch, seen, tip)?;
        if commits.len() > 1 && self.backlog == Backlog::TestNewest {
            report::say(&format!("{branch}: {} new commits, testing only the newest", commits.len()));
            commits = vec![tip.clone()];
        }
        for commit in commits {
            if !self.tester.pipeline.store.has_final_result(&commit) {
                self.test_unless_deleted(&commit)?;
            }
            if self.tester.pipeline.stop.is_raised() {
                return Ok(());
            }
        }
        self.remember(branch, tip)
    }

    fn commits_since(&self, branch: &str, seen: &CommitId, tip: &CommitId) -> Result<Vec<CommitId>> {
        if self.exists(seen)? {
            return self.tester.pipeline.repository.new_commits(seen, tip);
        }
        report::warn(&format!(
            "the last seen commit {} was deleted from the repository, only the tip of `{}` is tested",
            seen.short(),
            branch
        ));
        Ok(vec![tip.clone()])
    }

    /// Skips a commit that was deleted while it waited for its turn, as `git gc` does after a reset.
    fn test_unless_deleted(&self, commit: &CommitId) -> Result<()> {
        match self.tester.test(commit) {
            Ok(_) => Ok(()),
            // Looked up only after the failure, because the commit can vanish at any moment before it.
            Err(_) if !self.exists(commit)? => {
                report::warn(&format!("commit {} was deleted before its test, skipped", commit.short()));
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn exists(&self, commit: &CommitId) -> Result<bool> {
        Ok(self.tester.pipeline.repository.find_commit(commit.as_str())?.is_some())
    }

    fn remember(&self, branch: &str, tip: &CommitId) -> Result<()> {
        self.tester.pipeline.store.set_last_seen(branch, tip)
    }
}

#[cfg(test)]
mod tests;
