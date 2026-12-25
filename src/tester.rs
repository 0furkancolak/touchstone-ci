//! Tests a commit until there is a result: docker problems are retried, failed tests are not.
//! Then tells the user and tidies up.

use crate::container::ContainerRunner;
use crate::git::CommitId;
use crate::notify::Notifier;
use crate::pipeline::Pipeline;
use crate::progress::Event;
use crate::store::{PruneMode, RunRecord, Status};
use anyhow::Result;
use std::time::Duration;

const LONGEST_WAIT: Duration = Duration::from_secs(5 * 60);

/// The wait doubles after every attempt.
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub retries: u32,
    pub first_wait: Duration,
}

impl RetryPolicy {
    pub const NEVER: Self = Self { retries: 0, first_wait: Duration::ZERO };
}

pub struct Tester<'a, R> {
    pub pipeline: Pipeline<'a, R>,
    pub retry: RetryPolicy,
    pub notifier: Option<Notifier<'a>>,
    /// Delete older results after every run, so that this many are left.
    pub keep: Option<usize>,
}

impl<R: ContainerRunner> Tester<'_, R> {
    /// `None` if the program was stopped before the commit had its turn.
    pub fn test(&self, commit: &CommitId) -> Result<Option<RunRecord>> {
        let record = self.test_with_retries(commit)?;
        if let Some(record) = &record
            && !self.pipeline.stop.is_raised()
        {
            self.follow_up(record);
        }
        Ok(record)
    }

    fn test_with_retries(&self, commit: &CommitId) -> Result<Option<RunRecord>> {
        let RetryPolicy { retries, first_wait } = self.retry;
        let mut record = self.test_once(commit)?;
        let mut wait = first_wait;
        for retry in 1..=retries {
            if record.as_ref().is_none_or(|record| record.status != Status::Error) {
                break;
            }
            self.pipeline.progress.show(Event::Message(format!(
                "{}: retry {retry} of {retries} in {}s",
                commit.short(),
                wait.as_secs()
            )));
            self.pipeline.stop.sleep(wait);
            if self.pipeline.stop.is_raised() {
                break;
            }
            record = self.test_once(commit)?.or(record);
            wait = (wait * 2).min(LONGEST_WAIT);
        }
        Ok(record)
    }

    /// Holds a slot only during the test, so nobody waits for a pause between two attempts.
    fn test_once(&self, commit: &CommitId) -> Result<Option<RunRecord>> {
        let slot = self.pipeline.slots.take(self.pipeline.stop);
        slot.map(|_slot| self.pipeline.test_commit(commit)).transpose()
    }

    /// Problems here are only shown: they say nothing about the tested commit.
    fn follow_up(&self, record: &RunRecord) {
        let notified = self.notifier.as_ref().map_or(Ok(()), |notifier| notifier.send(record));
        if let Err(error) = notified {
            self.warn(format!("the notify command {error:#}"));
        }
        let pruned =
            self.keep.map_or(Ok(()), |keep| self.pipeline.store.prune(keep, PruneMode::Delete).map(drop));
        if let Err(error) = pruned {
            self.warn(format!("cannot delete old results: {error:#}"));
        }
    }

    fn warn(&self, message: String) {
        self.pipeline.progress.show(Event::Warning(message));
    }
}

#[cfg(test)]
mod tests;
