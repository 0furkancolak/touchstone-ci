//! Connects the command line to the modules that do the work.

mod check;
mod records;

use crate::cli::{Action, Arguments, JobsArgument, WatchArguments};
use crate::config::{self, Config};
use crate::dashboard::{self, Dashboard};
use crate::docker::{Docker, DockerRunner};
use crate::git::Repository;
use crate::init;
use crate::local::LocalSettings;
use crate::notify::{ErrorOutput, Notifier};
use crate::parallel::{self, Claims, Slots};
use crate::pipeline::Pipeline;
use crate::progress::{Labels, PlainProgress, Progress};
use crate::report;
use crate::stop::StopFlag;
use crate::store::{PruneMode, Status, StepOutput, Store, StoreLock};
use crate::tester::{RetryPolicy, Tester};
use crate::watch::{Backlog, Watcher};
use anyhow::{Context, Result};
use records::{Colors, ListFormat};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const EXIT_TESTS_FAILED: u8 = 1;
pub const EXIT_ERROR: u8 = 2;
const EXIT_INTERRUPTED: u8 = 130;
/// The screen needs far less to notice the end and to restore the terminal.
const SCREEN_END_TIMEOUT: Duration = Duration::from_secs(5);
const SCREEN_END_CHECK_INTERVAL: Duration = Duration::from_millis(20);

pub fn execute(arguments: Arguments) -> Result<ExitCode> {
    let repository = Repository::open(&arguments.repo)?;
    let store = Store::of(&repository);
    let load_config = |path: Option<PathBuf>| load_config(path, &arguments.repo);
    match arguments.action {
        Action::Watch(watch_arguments) => {
            let config = load_config(watch_arguments.config.config.clone())?;
            watch(&repository, &store, &config, watch_arguments)
        }
        Action::Run { commit, config, follow, jobs } => {
            let output = if follow { StepOutput::LogAndTerminal } else { StepOutput::LogOnly };
            run(&repository, &store, &load_config(config.config)?, &commit, output, jobs)
        }
        Action::List { json, limit } => {
            let format = if json { ListFormat::Json } else { ListFormat::Table };
            records::list(&store, limit.get(), format)
        }
        Action::Rerun { limit, config, jobs } => {
            rerun(&repository, &store, &load_config(config.config)?, limit.get(), jobs)
        }
        Action::Init => {
            let path = init::write_step_file(&arguments.repo)?;
            report::say(&format!("wrote {}, `touchstone-ci run` tries it", path.display()));
            Ok(ExitCode::SUCCESS)
        }
        Action::Check { config } => {
            let config = load_config(config.config)?;
            report::print(&check::summary(&config, &LocalSettings::load(&store)?))?;
            Ok(ExitCode::SUCCESS)
        }
        Action::Log { commit, color } => {
            let colors = if color { Colors::Shown } else { Colors::Hidden };
            records::print_log(&repository, &store, &commit, colors)
        }
        Action::Report { output, limit } => records::write_report(&store, &output, limit.get()),
        Action::Stats => records::show_stats(&store),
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

/// Everything a command that tests commits has to hold on to.
struct Session<'a> {
    repository: &'a Repository,
    store: &'a Store,
    config: &'a Config,
    local: LocalSettings,
    jobs: usize,
    stop: StopFlag,
    slots: Slots,
    _lock: StoreLock,
}

impl<'a> Session<'a> {
    /// Takes the repository for this process and clears what a killed one left behind.
    fn start(
        repository: &'a Repository,
        store: &'a Store,
        config: &'a Config,
        jobs: JobsArgument,
    ) -> Result<Self> {
        let local = LocalSettings::load(store)?;
        let jobs = jobs.jobs.or(local.jobs).unwrap_or(1);
        let stop = StopFlag::from_signals()?;
        let lock = store.lock()?;
        let removed = docker(store, &stop)?.remove_containers().context("docker is not usable")?;
        if removed > 0 {
            report::say(&format!("removed {removed} container(s) left by an earlier run"));
        }
        store.recover(&lock)?;
        Ok(Self { repository, store, config, local, jobs, stop, slots: Slots::new(jobs), _lock: lock })
    }

    fn runner(&self) -> Result<DockerRunner<'_>> {
        Ok(docker(self.store, &self.stop)?.with_config(self.config, &self.local.caches))
    }

    fn tester<'s>(
        &'s self,
        runner: &'s DockerRunner,
        progress: &'s dyn Progress,
        output: StepOutput,
        retry: RetryPolicy,
    ) -> Tester<'s, DockerRunner<'s>> {
        let Self { repository, store, config, stop, slots, .. } = self;
        let pipeline = Pipeline { repository, store, config, runner, stop, output, progress, slots };
        let (notifier, errors) = (self.local.notify.as_ref(), ErrorOutput::Terminal);
        let notifier = notifier.map(|settings| Notifier { settings, directory: store.root(), stop, errors });
        Tester { pipeline, retry, notifier, keep: self.local.keep }
    }

    /// Lines of several containers get mixed, so they have to say where they come from.
    fn labels(&self, commits_at_once: usize) -> Labels {
        let is_mixed = commits_at_once > 1 || self.config.images.len() > 1;
        if is_mixed { Labels::Shown } else { Labels::Hidden }
    }
}

fn docker<'a>(store: &Store, stop: &'a StopFlag) -> Result<Docker<'a>> {
    let owner = store.root().to_str().context("the repository path is not valid UTF-8")?;
    Ok(Docker::new(owner.to_owned(), stop))
}

fn watch(
    repository: &Repository,
    store: &Store,
    config: &Config,
    arguments: WatchArguments,
) -> Result<ExitCode> {
    if arguments.tui {
        dashboard::ensure_terminal()?;
    }
    let branches = branches_to_watch(repository, arguments.branches)?;
    let session = Session::start(repository, store, config, arguments.jobs)?;
    let retry =
        RetryPolicy { retries: arguments.retries, first_wait: Duration::from_secs(arguments.retry_wait) };
    let interval = Duration::from_secs(arguments.interval);
    let backlog = if arguments.latest_only { Backlog::TestNewest } else { Backlog::TestAll };
    let runner = session.runner()?;
    let watch_with = |progress: &dyn Progress, errors| {
        let mut tester = session.tester(&runner, progress, StepOutput::LogOnly, retry);
        tester.notifier = tester.notifier.map(|notifier| Notifier { errors, ..notifier });
        let (workers, claims, branches) = (session.jobs, Claims::default(), branches.clone());
        Watcher { tester, branches, backlog, workers, claims }.run(interval)
    };
    if arguments.tui {
        let dashboard = Arc::new(Dashboard::new(&branches));
        show_while(&dashboard, &session.stop, || watch_with(&*dashboard, ErrorOutput::Hidden))?;
    } else {
        report::say(&format!("watching {}, Ctrl-C stops", branches.join(", ")));
        let labels = session.labels(session.jobs.max(branches.len()));
        watch_with(&PlainProgress { labels }, ErrorOutput::Terminal)?;
    }
    report::say("stopped");
    Ok(ExitCode::SUCCESS)
}

/// Runs `work` behind the live screen. If the screen fails, the work is stopped too.
fn show_while(dashboard: &Arc<Dashboard>, stop: &StopFlag, work: impl FnOnce() -> Result<()>) -> Result<()> {
    let finished = StopFlag::default();
    let screen = {
        let (dashboard, stop, finished) = (Arc::clone(dashboard), stop.clone(), finished.clone());
        thread::spawn(move || {
            let result = dashboard.run(&stop, &finished);
            if result.is_err() {
                stop.raise();
            }
            result
        })
    };
    let result = work();
    finished.raise();
    result.and(screen_result(screen))
}

/// After the terminal was closed, reading its keys never returns. The end of the program ends that thread.
fn screen_result(screen: JoinHandle<Result<()>>) -> Result<()> {
    let started = Instant::now();
    while !screen.is_finished() {
        if started.elapsed() >= SCREEN_END_TIMEOUT {
            return Ok(());
        }
        thread::sleep(SCREEN_END_CHECK_INTERVAL);
    }
    screen.join().expect("the live screen does not panic")
}

fn branches_to_watch(repository: &Repository, mut branches: Vec<String>) -> Result<Vec<String>> {
    if branches.is_empty() {
        branches.push(repository.current_branch()?);
    }
    // Twice the same branch would be two threads for the same work.
    let mut known = HashSet::new();
    branches.retain(|branch| known.insert(branch.clone()));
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
    jobs: JobsArgument,
) -> Result<ExitCode> {
    let commit =
        repository.find_commit(revision)?.with_context(|| format!("`{revision}` is not a commit"))?;
    let session = Session::start(repository, store, config, jobs)?;
    let progress = PlainProgress { labels: session.labels(1) };
    let runner = session.runner()?;
    let record = session.tester(&runner, &progress, output, RetryPolicy::NEVER).test(&commit)?;
    Ok(exit_code(record.map_or(Status::Interrupted, |record| record.status)))
}

/// Tests commits again whose last result was not `passed`.
fn rerun(
    repository: &Repository,
    store: &Store,
    config: &Config,
    limit: usize,
    jobs: JobsArgument,
) -> Result<ExitCode> {
    let session = Session::start(repository, store, config, jobs)?;
    let mut commits = Vec::new();
    for record in store.runs()?.into_iter().flatten().filter(|record| record.status != Status::Passed) {
        if repository.find_commit(record.commit.as_str())?.is_some() {
            commits.push(record.commit);
        } else {
            report::warn(&format!(
                "commit {} was deleted from the repository, skipped",
                record.commit.short()
            ));
        }
    }
    commits.truncate(limit);
    commits.reverse();
    if commits.is_empty() {
        report::say("nothing to run again");
        return Ok(ExitCode::SUCCESS);
    }
    let progress = PlainProgress { labels: session.labels(session.jobs) };
    let runner = session.runner()?;
    let tester = session.tester(&runner, &progress, StepOutput::LogOnly, RetryPolicy::NEVER);
    let records = parallel::map(commits, session.jobs, |commit| tester.test(&commit));
    let records = records.into_iter().collect::<Result<Vec<_>>>()?;
    let statuses =
        records.iter().map(|record| record.as_ref().map_or(Status::Interrupted, |record| record.status));
    Ok(exit_code(Status::overall(statuses)))
}

fn exit_code(status: Status) -> ExitCode {
    match status {
        Status::Passed | Status::Skipped => ExitCode::SUCCESS,
        Status::Failed | Status::TimedOut => ExitCode::from(EXIT_TESTS_FAILED),
        Status::Interrupted => ExitCode::from(EXIT_INTERRUPTED),
        Status::Error | Status::Running => ExitCode::from(EXIT_ERROR),
    }
}

fn clean(store: &Store) -> Result<ExitCode> {
    let lock = store.lock()?;
    let removed = docker(store, &StopFlag::never())?.remove_containers()?;
    store.recover(&lock)?;
    report::say(&format!("removed {removed} container(s)"));
    Ok(ExitCode::SUCCESS)
}
