//! Connects the command line to the modules that do the work.

mod records;

use crate::cli::{Action, Arguments, WatchArguments};
use crate::config::{self, Config};
use crate::docker::{Docker, DockerRunner};
use crate::git::Repository;
use crate::local::LocalSettings;
use crate::notify::Notifier;
use crate::pipeline::Pipeline;
use crate::report;
use crate::stop::StopFlag;
use crate::store::{PruneMode, Status, StepOutput, Store, StoreLock};
use crate::tester::{RetryPolicy, Tester};
use crate::watch::{Backlog, Watcher};
use anyhow::{Context, Result};
use records::ListFormat;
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
        Action::Watch(watch_arguments) => {
            let config = load_config(watch_arguments.config.config.clone())?;
            watch(&repository, &store, &config, watch_arguments)
        }
        Action::Run { commit, config, follow } => {
            let output = if follow { StepOutput::LogAndTerminal } else { StepOutput::LogOnly };
            run(&repository, &store, &load_config(config.config)?, &commit, output)
        }
        Action::List { json, limit } => {
            let format = if json { ListFormat::Json } else { ListFormat::Table };
            records::list(&store, limit.get(), format)
        }
        Action::Log { commit } => records::print_log(&repository, &store, &commit),
        Action::Status { commit } => records::status(&repository, &store, &commit),
        Action::Prune { keep, dry_run } => {
            let mode = if dry_run { PruneMode::DryRun } else { PruneMode::Delete };
            records::prune(&store, keep, mode)
        }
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
    arguments: WatchArguments,
) -> Result<ExitCode> {
    let branches = branches_to_watch(repository, arguments.branches)?;
    let backlog = if arguments.latest_only { Backlog::TestNewest } else { Backlog::TestAll };
    let retry =
        RetryPolicy { retries: arguments.retries, first_wait: Duration::from_secs(arguments.retry_wait) };
    let local = LocalSettings::load(store)?;
    let stop = StopFlag::from_signals()?;
    let (runner, _lock) = prepare(store, config, &local, &stop)?;
    report::say(&format!("watching {}, Ctrl-C stops", branches.join(", ")));
    let output = StepOutput::LogOnly;
    let pipeline = Pipeline { repository, store, config, runner: &runner, stop: &stop, output };
    let tester = Tester { pipeline, retry, notifier: notifier(store, &local, &stop) };
    Watcher { tester, branches, backlog }.run(Duration::from_secs(arguments.interval))?;
    report::say("stopped");
    Ok(ExitCode::SUCCESS)
}

fn branches_to_watch(repository: &Repository, mut branches: Vec<String>) -> Result<Vec<String>> {
    if branches.is_empty() {
        branches.push(repository.current_branch()?);
    }
    for branch in &branches {
        repository
            .branch_tip(branch)?
            .with_context(|| format!("there is no branch `{branch}` with a commit"))?;
    }
    Ok(branches)
}

fn run(
    repository: &Repository,
    store: &Store,
    config: &Config,
    revision: &str,
    output: StepOutput,
) -> Result<ExitCode> {
    let commit =
        repository.find_commit(revision)?.with_context(|| format!("`{revision}` is not a commit"))?;
    let local = LocalSettings::load(store)?;
    let stop = StopFlag::from_signals()?;
    let (runner, _lock) = prepare(store, config, &local, &stop)?;
    let pipeline = Pipeline { repository, store, config, runner: &runner, stop: &stop, output };
    let record = Tester { pipeline, retry: RetryPolicy::NEVER, notifier: notifier(store, &local, &stop) }
        .test(&commit)?;
    Ok(match record.status {
        Status::Passed => ExitCode::SUCCESS,
        Status::Failed | Status::TimedOut => ExitCode::from(EXIT_TESTS_FAILED),
        Status::Interrupted => ExitCode::from(EXIT_INTERRUPTED),
        Status::Error | Status::Running => ExitCode::from(EXIT_ERROR),
    })
}

fn notifier<'a>(store: &'a Store, local: &'a LocalSettings, stop: &'a StopFlag) -> Option<Notifier<'a>> {
    local.notify.as_ref().map(|settings| Notifier { settings, directory: store.root(), stop })
}

/// Takes the repository for this process and clears what a killed one left behind.
fn prepare<'a>(
    store: &Store,
    config: &'a Config,
    local: &'a LocalSettings,
    stop: &'a StopFlag,
) -> Result<(DockerRunner<'a>, StoreLock)> {
    let lock = store.lock()?;
    let docker = Docker::new(container_owner(store)?, stop);
    let removed = docker.remove_containers().context("docker is not usable")?;
    if removed > 0 {
        report::say(&format!("removed {removed} container(s) left by an earlier run"));
    }
    store.recover(&lock)?;
    Ok((docker.with_config(config, &local.caches), lock))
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
