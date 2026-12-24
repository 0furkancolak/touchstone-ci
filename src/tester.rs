//! Tests a commit until there is a result: docker problems are retried, failed tests are not.

use crate::container::ContainerRunner;
use crate::git::CommitId;
use crate::notify::Notifier;
use crate::pipeline::Pipeline;
use crate::report;
use crate::store::{RunRecord, Status};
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
}

impl<R: ContainerRunner> Tester<'_, R> {
    /// Notifies once, after the last attempt, and not when the user stopped the run.
    pub fn test(&self, commit: &CommitId) -> Result<RunRecord> {
        let record = self.test_with_retries(commit)?;
        if let Some(notifier) = &self.notifier
            && !self.pipeline.stop.is_raised()
        {
            notifier.send(&record);
        }
        Ok(record)
    }

    fn test_with_retries(&self, commit: &CommitId) -> Result<RunRecord> {
        let RetryPolicy { retries, first_wait } = self.retry;
        let mut record = self.pipeline.test_commit(commit)?;
        let mut wait = first_wait;
        for retry in 1..=retries {
            if record.status != Status::Error {
                break;
            }
            report::say(&format!("retry {retry} of {retries} in {}s", wait.as_secs()));
            self.pipeline.stop.sleep(wait);
            if self.pipeline.stop.is_raised() {
                break;
            }
            record = self.pipeline.test_commit(commit)?;
            wait = (wait * 2).min(LONGEST_WAIT);
        }
        Ok(record)
    }
}

#[cfg(test)]
mod tests;
