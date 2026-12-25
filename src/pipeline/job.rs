use super::{Pipeline, Prepared};
use crate::artifacts::Collector;
use crate::config::{Step, When};
use crate::container::{ContainerId, ContainerRunner, Job, StepEnding};
use crate::git::CommitId;
use crate::progress::Event;
use crate::report;
use crate::store::{ImageRecord, JobRecord, RunLog, Status, StepRecord, milliseconds};
use anyhow::Result;
use std::path::Path;
use std::time::Instant;

/// Runs the steps for one commit in one image.
pub struct JobRun<'a, R> {
    pub pipeline: &'a Pipeline<'a, R>,
    pub commit: &'a CommitId,
    /// Position of the image in the step file.
    pub index: usize,
    pub job: Job<'a>,
}

enum Decision {
    Run,
    Skip,
    /// Not worth a line: the step waits for a result that did not come.
    PassOver,
}

impl<R: ContainerRunner> JobRun<'_, R> {
    pub fn run(&self, prepared: Result<&Prepared>) -> Result<JobRecord> {
        let limits = &self.pipeline.config.limits;
        let mut log = self.pipeline.store.create_log(
            self.commit,
            self.index,
            limits.log_bytes(),
            self.pipeline.output,
        )?;
        let started = Instant::now();
        let mut steps = Vec::new();
        let outcome = prepared.and_then(|prepared| self.run_in_container(prepared, &mut steps, &mut log));
        self.remove_container();

        let (status, error) = self.judge(outcome, &steps);
        let duration_ms = milliseconds(started.elapsed());
        let image = ImageRecord { image: self.job.image.to_owned(), status, duration_ms, error };
        log.note(&report::image_finished(&image))?;
        Ok(JobRecord { image, steps })
    }

    fn remove_container(&self) {
        if let Err(error) = self.pipeline.runner.remove_containers(&self.job) {
            self.warn(format!(
                "containers may be left behind, `touchstone-ci clean` removes them: {error:#}"
            ));
        }
    }

    fn judge(&self, outcome: Result<()>, steps: &[StepRecord]) -> (Status, Option<String>) {
        match outcome {
            Err(_) if self.pipeline.stop.is_raised() => (Status::Interrupted, None),
            Err(error) => (Status::Error, Some(format!("{error:#}"))),
            Ok(()) if self.is_unfinished(steps) => (Status::Interrupted, None),
            Ok(()) => (first_problem(steps), None),
        }
    }

    /// Stopped between two steps, so no step carries the interruption.
    fn is_unfinished(&self, steps: &[StepRecord]) -> bool {
        self.pipeline.stop.is_raised()
            && first_problem(steps) == Status::Passed
            && steps.len() < self.pipeline.config.steps.len()
    }

    fn run_in_container(
        &self,
        prepared: &Prepared,
        steps: &mut Vec<StepRecord>,
        log: &mut RunLog,
    ) -> Result<()> {
        let runner = self.pipeline.runner;
        let container = runner.start(&self.job, &prepared.work.source(), log)?;
        let mut collector = Collector {
            runner,
            container: &container,
            scratch_file: prepared.work.archive(self.index),
            target: self.pipeline.store.artifacts_dir(self.commit, self.index),
            remaining_bytes: self.pipeline.config.limits.artifact_bytes(),
        };
        for step in &self.pipeline.config.steps {
            if self.pipeline.stop.is_raised() {
                break;
            }
            match decide(step, first_problem(steps), prepared.changed_files.as_deref()) {
                Decision::PassOver => continue,
                Decision::Skip => steps.push(self.skip_step(step, log)?),
                Decision::Run => {
                    steps.push(self.run_step(&container, step, log)?);
                    self.collect_artifacts(&mut collector, step, log)?;
                }
            }
        }
        Ok(())
    }

    fn skip_step(&self, step: &Step, log: &mut RunLog) -> Result<StepRecord> {
        let record = self.record(step, Status::Skipped, None, Instant::now());
        self.finish_step(&record, log)?;
        Ok(record)
    }

    fn run_step(&self, container: &ContainerId, step: &Step, log: &mut RunLog) -> Result<StepRecord> {
        log.note(&format!("step: {}", step.name))?;
        self.pipeline.progress.show(Event::StepStarted {
            commit: self.commit,
            image: self.job.image,
            step: &step.name,
        });
        let started = Instant::now();
        let ending = self.pipeline.runner.run_step(container, &step.run, log)?;
        let (status, exit_code) = match ending {
            StepEnding::Passed => (Status::Passed, Some(0)),
            StepEnding::Failed { exit_code } => (Status::Failed, Some(exit_code)),
            StepEnding::TimedOut => (Status::TimedOut, None),
            StepEnding::Interrupted => (Status::Interrupted, None),
            StepEnding::DiskFull => {
                log.note("the container wrote more than `limits.disk_mb` allows")?;
                (Status::Failed, None)
            }
        };
        let record = self.record(step, status, exit_code, started);
        self.finish_step(&record, log)?;
        Ok(record)
    }

    fn record(&self, step: &Step, status: Status, exit_code: Option<i32>, started: Instant) -> StepRecord {
        StepRecord {
            name: step.name.clone(),
            image: Some(self.job.image.to_owned()),
            status,
            exit_code,
            duration_ms: milliseconds(started.elapsed()),
        }
    }

    fn finish_step(&self, record: &StepRecord, log: &mut RunLog) -> Result<()> {
        log.note(&report::step_finished(record))?;
        self.pipeline.progress.show(Event::StepFinished { commit: self.commit, step: record });
        Ok(())
    }

    /// A missing or too large artifact is reported, but it is not a failed test.
    fn collect_artifacts(&self, collector: &mut Collector<R>, step: &Step, log: &mut RunLog) -> Result<()> {
        for path in &step.artifacts {
            if self.pipeline.stop.is_raised() {
                break;
            }
            if let Err(error) = collector.collect(path) {
                let message = format!("artifact {path} was not kept: {error:#}");
                log.note(&message)?;
                self.warn(message);
            }
        }
        Ok(())
    }

    fn warn(&self, message: String) {
        self.pipeline.progress.show(Event::Warning(message));
    }
}

fn first_problem(steps: &[StepRecord]) -> Status {
    let problem = steps.iter().map(|step| step.status).find(|status| !status.is_fine());
    problem.unwrap_or(Status::Passed)
}

fn decide(step: &Step, status: Status, changed_files: Option<&[String]>) -> Decision {
    let is_wanted = match step.when {
        When::Success => status == Status::Passed,
        When::Failure => status != Status::Passed,
        When::Always => true,
    };
    if !is_wanted {
        Decision::PassOver
    } else if step.changed.is_empty() || touches(changed_files.unwrap_or_default(), &step.changed) {
        Decision::Run
    } else {
        Decision::Skip
    }
}

fn touches(changed_files: &[String], paths: &[String]) -> bool {
    changed_files.iter().any(|file| paths.iter().any(|path| Path::new(file).starts_with(path)))
}
