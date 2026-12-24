//! Decides when a commit is tested again: only after docker problems, never after failed tests.

use crate::container::ContainerRunner;
use crate::git::CommitId;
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
}

impl<R: ContainerRunner> Tester<'_, R> {
    pub fn test(&self, commit: &CommitId) -> Result<RunRecord> {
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
