//! Tests one commit in every image of the step file and saves the result.

mod job;

use crate::config::Config;
use crate::container::{ContainerRunner, Job};
use crate::git::{CommitId, Repository};
use crate::parallel::{self, Slots};
use crate::progress::{Event, Progress};
use crate::stop::StopFlag;
use crate::store::{JobRecord, RunRecord, Status, StepOutput, Store, WorkDir, milliseconds};
use anyhow::{Result, anyhow};
use job::JobRun;
use std::time::Instant;

const MAX_SUBJECT_CHARS: usize = 200;

pub struct Pipeline<'a, R> {
    pub repository: &'a Repository,
    pub store: &'a Store,
    pub config: &'a Config,
    pub runner: &'a R,
    pub stop: &'a StopFlag,
    pub output: StepOutput,
    pub progress: &'a dyn Progress,
    pub slots: &'a Slots,
}

/// What all jobs of a commit share.
struct Prepared {
    work: WorkDir,
    /// `None` if no step asks for it.
    changed_files: Option<Vec<String>>,
}

impl<R: ContainerRunner> Pipeline<'_, R> {
    /// Fails only if the result cannot be kept. Every other problem becomes part of the result.
    /// The caller holds one slot; further images use the slots that are free right now.
    pub fn test_commit(&self, commit: &CommitId) -> Result<RunRecord> {
        let subject = self.repository.subject(commit)?.chars().take(MAX_SUBJECT_CHARS).collect();
        let mut record = self.store.begin_run(commit, subject)?;
        self.progress.show(Event::RunStarted(&record));
        let started = Instant::now();

        let prepared = self.prepare(commit).map_err(|error| format!("{error:#}"));
        for job in self.run_jobs(commit, &prepared)? {
            record.steps.extend(job.steps);
            record.images.push(job.image);
        }

        record.duration_ms = milliseconds(started.elapsed());
        record.status = Status::overall(record.images.iter().map(|image| image.status));
        record.error = record.images.iter().find_map(|image| image.error.clone());
        self.store.finish_run(&record)?;
        self.progress.show(Event::RunFinished(&record));
        Ok(record)
    }

    fn prepare(&self, commit: &CommitId) -> Result<Prepared> {
        let work = self.store.create_work_dir(commit)?;
        self.repository.export(commit, &work.source(), &work.index(), self.stop)?;
        let is_needed = self.config.steps.iter().any(|step| !step.changed.is_empty());
        let changed_files = is_needed.then(|| self.repository.changed_files(commit)).transpose()?;
        Ok(Prepared { work, changed_files })
    }

    fn run_jobs(&self, commit: &CommitId, prepared: &Result<Prepared, String>) -> Result<Vec<JobRecord>> {
        let images = &self.config.images;
        let extra_slots: Vec<_> = (1..images.len()).map_while(|_| self.slots.try_take()).collect();
        let jobs: Vec<_> = images.iter().enumerate().collect();
        let records = parallel::map(jobs, 1 + extra_slots.len(), |(index, image)| {
            let prepared = prepared.as_ref().map_err(|error| anyhow!(error.clone()));
            let job = Job { name: format!("{commit}/{index}"), image };
            JobRun { pipeline: self, commit, index, job }.run(prepared)
        });
        records.into_iter().collect()
    }
}

#[cfg(test)]
mod tests;
