//! Tests one commit: export, start a container, run the steps, clean up, save the result.

use crate::config::{Config, Step};
use crate::container::{ContainerId, ContainerRunner, StepEnding};
use crate::git::{CommitId, Repository};
use crate::report;
use crate::stop::StopFlag;
use crate::store::{RunLog, RunRecord, Status, StepOutput, StepRecord, Store, milliseconds};
use anyhow::Result;
use std::time::Instant;

const MAX_SUBJECT_CHARS: usize = 200;

pub struct Pipeline<'a, R> {
    pub repository: &'a Repository,
    pub store: &'a Store,
    pub config: &'a Config,
    pub runner: &'a R,
    pub stop: &'a StopFlag,
    pub output: StepOutput,
}

impl<R: ContainerRunner> Pipeline<'_, R> {
    /// Fails only if the result cannot be kept. Every other problem becomes part of the result.
    pub fn test_commit(&self, commit: &CommitId) -> Result<RunRecord> {
        let subject = self.repository.subject(commit)?.chars().take(MAX_SUBJECT_CHARS).collect();
        let (mut record, mut log) =
            self.store.begin_run(commit, subject, self.config.limits.log_bytes(), self.output)?;
        report::say(&report::run_started(&record));
        let started = Instant::now();

        let outcome = self.export_and_run(&mut record, &mut log);
        let cleanup = self.runner.remove_containers();

        record.duration_ms = milliseconds(started.elapsed());
        self.set_status(&mut record, outcome);
        if let Err(error) = cleanup {
            report::warn(&format!(
                "containers may be left behind, `touchstone-ci clean` removes them: {error:#}"
            ));
        }
        log.note(&report::run_finished(&record))?;
        self.store.save(&record)?;
        report::say(&report::run_finished(&record));
        Ok(record)
    }

    fn set_status(&self, record: &mut RunRecord, outcome: Result<Status>) {
        record.status = match outcome {
            Ok(status) => status,
            Err(_) if self.stop.is_raised() => Status::Interrupted,
            Err(error) => {
                record.error = Some(format!("{error:#}"));
                Status::Error
            }
        };
    }

    fn export_and_run(&self, record: &mut RunRecord, log: &mut RunLog) -> Result<Status> {
        let work = self.store.create_work_dir()?;
        self.repository.export(&record.commit, &work.source(), &work.index(), self.stop)?;
        let container = self.runner.start(&work.source(), log)?;
        self.run_steps(&container, record, log)
    }

    fn run_steps(&self, container: &ContainerId, record: &mut RunRecord, log: &mut RunLog) -> Result<Status> {
        for step in &self.config.steps {
            if self.stop.is_raised() {
                return Ok(Status::Interrupted);
            }
            let result = self.run_step(container, step, log)?;
            let status = result.status;
            record.steps.push(result);
            if status != Status::Passed {
                return Ok(status);
            }
        }
        Ok(Status::Passed)
    }

    fn run_step(&self, container: &ContainerId, step: &Step, log: &mut RunLog) -> Result<StepRecord> {
        log.note(&format!("step: {}", step.name))?;
        report::say(&format!("  {}: running", step.name));
        let started = Instant::now();
        let ending = self.runner.run_step(container, &step.run, log)?;
        let (status, exit_code) = match ending {
            StepEnding::Passed => (Status::Passed, Some(0)),
            StepEnding::Failed { exit_code } => (Status::Failed, Some(exit_code)),
            StepEnding::TimedOut => (Status::TimedOut, None),
            StepEnding::Interrupted => (Status::Interrupted, None),
        };
        let duration_ms = milliseconds(started.elapsed());
        let result = StepRecord { name: step.name.clone(), status, exit_code, duration_ms };
        log.note(&report::step_finished(&result))?;
        report::say(&format!("  {}", report::step_finished(&result)));
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
