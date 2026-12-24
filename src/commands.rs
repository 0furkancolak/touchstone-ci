//! Connects the command line to the modules that do the work.

use crate::cli::{Action, Arguments};
use crate::config::{self, Config};
use crate::docker::{Docker, DockerRunner};
use crate::git::{CommitId, Repository};
use crate::pipeline::Pipeline;
use crate::report;
use crate::stop::StopFlag;
use crate::store::{Status, Store, StoreLock, unix_now_ms};
use crate::watch::Watcher;
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const EXIT_TESTS_FAILED: u8 = 1;
pub const EXIT_ERROR: u8 = 2;
const EXIT_INTERRUPTED: u8 = 130;

pub fn execute(arguments: Arguments) -> Result<ExitCode> {
    let repository = Repository::open(&arguments.repo)?;
    let store = Store::of(&repository);
    let load_config = |path: Option<PathBuf>| load_config(path, &arguments.repo);
    match arguments.action {
        Action::Watch { branch, interval, config } => {
            let config = load_config(config.config)?;
            watch(&repository, &store, &config, branch, Duration::from_secs(interval))
        }
        Action::Run { commit, config } => run(&repository, &store, &load_config(config.config)?, &commit),
        Action::List { limit } => list(&store, limit.get()),
        Action::Log { commit } => print_log(&repository, &store, &commit),
        Action::Clean => clean(&store),
    }
}

/// The file comes from the working tree, not from the tested commit,
/// so that a commit cannot loosen its own limits.
fn load_config(path: Option<PathBuf>, repository: &Path) -> Result<Config> {
    Config::load(&path.unwrap_or_else(|| repository.join(config::FILE_NAME)))
}

fn watch(
    repository: &Repository,
    store: &Store,
    config: &Config,
    branch: Option<String>,
    interval: Duration,
) -> Result<ExitCode> {
    let branch = branch.map_or_else(|| repository.current_branch(), Ok)?;
    repository
        .branch_tip(&branch)?
        .with_context(|| format!("there is no branch `{branch}` with a commit"))?;
    let stop = StopFlag::from_signals()?;
    let (runner, _lock) = prepare(store, config, &stop)?;
    report::say(&format!("watching branch {branch}, Ctrl-C stops"));
    let pipeline = Pipeline { repository, store, config, runner: &runner, stop: &stop };
    Watcher { pipeline, branch }.run(interval)?;
    report::say("stopped");
    Ok(ExitCode::SUCCESS)
}

fn run(repository: &Repository, store: &Store, config: &Config, revision: &str) -> Result<ExitCode> {
    let commit =
        repository.find_commit(revision)?.with_context(|| format!("`{revision}` is not a commit"))?;
    let stop = StopFlag::from_signals()?;
    let (runner, _lock) = prepare(store, config, &stop)?;
    let pipeline = Pipeline { repository, store, config, runner: &runner, stop: &stop };
    let record = pipeline.test_commit(&commit)?;
    Ok(match record.status {
        Status::Passed => ExitCode::SUCCESS,
        Status::Failed | Status::TimedOut => ExitCode::from(EXIT_TESTS_FAILED),
        Status::Interrupted => ExitCode::from(EXIT_INTERRUPTED),
        Status::Error | Status::Running => ExitCode::from(EXIT_ERROR),
    })
}

/// Takes the repository for this process and clears what a killed one left behind.
fn prepare<'a>(
    store: &Store,
    config: &'a Config,
    stop: &'a StopFlag,
) -> Result<(DockerRunner<'a>, StoreLock)> {
    let lock = store.lock()?;
    let docker = Docker::new(container_owner(store)?, stop);
    let removed = docker.remove_containers().context("docker is not usable")?;
    if removed > 0 {
        report::say(&format!("removed {removed} container(s) left by an earlier run"));
    }
    store.recover(&lock)?;
    Ok((docker.with_config(config), lock))
}

fn list(store: &Store, limit: usize) -> Result<ExitCode> {
    let mut records = Vec::new();
    for run in store.runs()? {
        match run {
            Ok(record) => records.push(record),
            Err(error) => report::warn(&format!("{error:#}")),
        }
    }
    records.truncate(limit);
    report::print(&report::run_list(&records, unix_now_ms()))?;
    Ok(ExitCode::SUCCESS)
}

fn print_log(repository: &Repository, store: &Store, revision: &str) -> Result<ExitCode> {
    let commit = find_tested_commit(repository, store, revision)?;
    let log = fs::read(store.log_path(&commit))
        .with_context(|| format!("there is no log for commit {}", commit.short()))?;
    report::print(&String::from_utf8_lossy(&log))?;
    Ok(ExitCode::SUCCESS)
}

fn find_tested_commit(repository: &Repository, store: &Store, revision: &str) -> Result<CommitId> {
    if let Some(commit) = store.find_run(revision)? {
        return Ok(commit);
    }
    repository.find_commit(revision)?.with_context(|| format!("`{revision}` is neither a run nor a commit"))
}

fn clean(store: &Store) -> Result<ExitCode> {
    let lock = store.lock()?;
    let removed = Docker::new(container_owner(store)?, &StopFlag::never()).remove_containers()?;
    store.recover(&lock)?;
    report::say(&format!("removed {removed} container(s)"));
    Ok(ExitCode::SUCCESS)
}

fn container_owner(store: &Store) -> Result<String> {
    let path = store.root().to_str().context("the repository path is not valid UTF-8")?;
    Ok(path.to_owned())
}
