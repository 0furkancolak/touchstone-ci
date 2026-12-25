//! Finds the commits that arrived on the watched branches and hands them over, oldest first.

use crate::container::ContainerRunner;
use crate::git::CommitId;
use crate::parallel::{self, Claims};
use crate::progress::Event;
use crate::tester::Tester;
use anyhow::Result;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub struct Watcher<'a, R> {
    pub tester: Tester<'a, R>,
    pub branches: Vec<String>,
    pub backlog: Backlog,
    /// How many commits of a branch are taken on at once.
    pub workers: usize,
    pub claims: Claims,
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
    /// Returns when the stop flag is raised. Each branch has its own thread, so that a slow
    /// commit on one of them does not hide new commits on another.
    pub fn run(&self, interval: Duration) -> Result<()> {
        let branches = self.branches.iter().collect();
        let ended = parallel::map(branches, self.branches.len(), |branch: &String| {
            let result = self.watch_branch(branch, interval);
            if result.is_err() {
                // Without this the other branches would go on and the error would never be shown.
                self.tester.pipeline.stop.raise();
            }
            result
        });
        ended.into_iter().collect()
    }

    fn watch_branch(&self, branch: &str, interval: Duration) -> Result<()> {
        let mut previous = BranchState::Present;
        while !self.tester.pipeline.stop.is_raised() {
            let state = self.poll(branch)?;
            if state == BranchState::Missing && previous == BranchState::Present {
                self.warn(format!("branch `{branch}` does not exist now, waiting for it"));
            }
            previous = state;
            self.tester.pipeline.stop.sleep(interval);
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
            let message = format!("{branch}: {} new commits, testing only the newest", commits.len());
            self.tester.pipeline.progress.show(Event::Message(message));
            commits = vec![tip.clone()];
        }
        let waiting = AtomicUsize::new(commits.len());
        self.tester.pipeline.progress.show(Event::Waiting { branch, commits: commits.len() });
        let tested = parallel::map(commits, self.workers, |commit| {
            let result = self.test_if_new(&commit);
            let commits = waiting.fetch_sub(1, Ordering::SeqCst) - 1;
            self.tester.pipeline.progress.show(Event::Waiting { branch, commits });
            result
        });
        tested.into_iter().collect::<Result<()>>()?;
        if self.tester.pipeline.stop.is_raised() { Ok(()) } else { self.remember(branch, tip) }
    }

    /// Another branch may be testing the same commit right now. Then its result counts for both.
    fn test_if_new(&self, commit: &CommitId) -> Result<()> {
        let Some(_claim) = self.claims.claim(commit, self.tester.pipeline.stop) else {
            return Ok(());
        };
        if self.tester.pipeline.store.has_final_result(commit) {
            return Ok(());
        }
        self.test_unless_deleted(commit)
    }

    fn commits_since(&self, branch: &str, seen: &CommitId, tip: &CommitId) -> Result<Vec<CommitId>> {
        if self.exists(seen)? {
            return self.tester.pipeline.repository.new_commits(seen, tip);
        }
        self.warn(format!(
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
                self.warn(format!("commit {} was deleted before its test, skipped", commit.short()));
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn warn(&self, message: String) {
        self.tester.pipeline.progress.show(Event::Warning(message));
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
