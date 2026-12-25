//! Commands that only deal with the results of past runs. None of them needs docker.

use super::{EXIT_ERROR, EXIT_TESTS_FAILED};
use crate::git::{CommitId, Repository};
use crate::html::{self, ReportedRun};
use crate::report;
use crate::stats;
use crate::store::{PruneMode, RunRecord, Status, Store, unix_now_ms};
use anyhow::{Context, Result, ensure};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::ExitCode;

/// Also used for interrupted runs: nobody knows yet whether the commit is good.
const EXIT_NO_RESULT: u8 = 3;
const MAX_REPORTED_LOG_BYTES: u64 = 64 * 1024;

pub enum ListFormat {
    Table,
    Json,
}

pub enum Colors {
    Hidden,
    Shown,
}

pub fn list(store: &Store, limit: usize, format: ListFormat) -> Result<ExitCode> {
    let records = newest_records(store, limit)?;
    report::print(&match format {
        ListFormat::Table => report::run_list(&records, unix_now_ms()),
        ListFormat::Json => serde_json::to_string_pretty(&records)? + "\n",
    })?;
    Ok(ExitCode::SUCCESS)
}

fn newest_records(store: &Store, limit: usize) -> Result<Vec<RunRecord>> {
    let mut records = Vec::new();
    for run in store.runs()? {
        match run {
            Ok(record) => records.push(record),
            Err(error) => report::warn(&format!("{error:#}")),
        }
    }
    records.truncate(limit);
    Ok(records)
}

pub fn write_report(store: &Store, output: &Path, limit: usize) -> Result<ExitCode> {
    let mut runs = Vec::new();
    for record in newest_records(store, limit)? {
        let logs =
            store.log_paths(&record.commit).iter().map(|path| read_end(path)).collect::<Result<_>>()?;
        runs.push(ReportedRun { record, logs });
    }
    html::write(output, &html::page(&runs, &stats::collect(&store.history()?)))?;
    report::say(&format!("wrote {}", output.display()));
    Ok(ExitCode::SUCCESS)
}

/// Failures are explained at the end of a log, and whole logs would make the page too heavy.
fn read_end(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let skipped = file.metadata()?.len().saturating_sub(MAX_REPORTED_LOG_BYTES);
    file.seek(SeekFrom::Start(skipped))?;
    let mut end = Vec::new();
    file.take(MAX_REPORTED_LOG_BYTES).read_to_end(&mut end)?;
    let end = String::from_utf8_lossy(&end);
    Ok(if skipped > 0 { format!("[{skipped} bytes left out]\n{end}") } else { end.into_owned() })
}

pub fn print_log(repository: &Repository, store: &Store, revision: &str, colors: Colors) -> Result<ExitCode> {
    let commit = find_tested_commit(repository, store, revision)?;
    let paths = store.log_paths(&commit);
    ensure!(!paths.is_empty(), "there is no log for commit {}", commit.short());
    let images = store.run(&commit).ok().flatten().map_or_else(Vec::new, |record| record.images);
    for (position, path) in paths.iter().enumerate() {
        if let Some(image) = images.get(position).filter(|_| images.len() > 1) {
            report::print(&format!("== {} ==\n", image.image))?;
        }
        let log = fs::read(path)?;
        let log = String::from_utf8_lossy(&log);
        match colors {
            Colors::Hidden => report::print(&log)?,
            Colors::Shown => report::print_colored(&log)?,
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn status(repository: &Repository, store: &Store, revision: &str) -> Result<ExitCode> {
    let commit = find_tested_commit(repository, store, revision)?;
    let Some(record) = store.run(&commit)? else {
        report::print(&format!("{} not tested\n", commit.short()))?;
        return Ok(ExitCode::from(EXIT_NO_RESULT));
    };
    report::print(&report::run_status(&record))?;
    for index in 0..record.images.len() {
        let artifacts = store.artifacts_dir(&commit, index);
        if artifacts.exists() {
            report::print(&format!("artifacts: {}\n", artifacts.display()))?;
        }
    }
    Ok(match record.status {
        Status::Passed => ExitCode::SUCCESS,
        Status::Failed | Status::TimedOut => ExitCode::from(EXIT_TESTS_FAILED),
        Status::Error => ExitCode::from(EXIT_ERROR),
        Status::Running | Status::Interrupted | Status::Skipped => ExitCode::from(EXIT_NO_RESULT),
    })
}

pub fn show_stats(store: &Store) -> Result<ExitCode> {
    report::print(&stats::table(&stats::collect(&store.history()?)))?;
    Ok(ExitCode::SUCCESS)
}

pub fn prune(store: &Store, keep: usize, mode: PruneMode) -> Result<ExitCode> {
    let old_runs = store.prune(keep, mode)?;
    let action = match mode {
        PruneMode::DryRun => "would delete",
        PruneMode::Delete => "deleted",
    };
    let mut answer = String::new();
    for run in &old_runs {
        let subject = run.record.as_ref().map_or("(damaged result)", |record| record.subject.as_str());
        answer += &format!("{action} {} {subject}\n", run.commit.short());
    }
    report::print(&format!("{answer}{action} {} run(s)\n", old_runs.len()))?;
    Ok(ExitCode::SUCCESS)
}

fn find_tested_commit(repository: &Repository, store: &Store, revision: &str) -> Result<CommitId> {
    if let Some(commit) = store.find_run(revision)? {
        return Ok(commit);
    }
    repository.find_commit(revision)?.with_context(|| format!("`{revision}` is neither a run nor a commit"))
}
