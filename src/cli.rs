use crate::config::check_range;
use crate::local::JOBS_RANGE;
use clap::{Args, Parser, Subcommand};
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Tests every new commit of a local git branch in an isolated Docker container.
#[derive(Parser)]
#[command(version)]
pub struct Arguments {
    /// Path of the git repository
    #[arg(long, global = true, default_value = ".")]
    pub repo: PathBuf,
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Subcommand)]
pub enum Action {
    /// Wait for new commits on one or more branches and test each of them
    Watch(WatchArguments),
    /// Test one commit now
    Run {
        #[arg(default_value = "HEAD")]
        commit: String,
        #[command(flatten)]
        config: ConfigArgument,
        /// Also show the output of the steps while they run
        #[arg(long)]
        follow: bool,
        #[command(flatten)]
        jobs: JobsArgument,
    },
    /// Test the newest commits again that did not pass, oldest first
    Rerun {
        /// How many of them at most
        #[arg(long, default_value = "10")]
        limit: NonZeroUsize,
        #[command(flatten)]
        config: ConfigArgument,
        #[command(flatten)]
        jobs: JobsArgument,
    },
    /// Write a step file that fits the project, unless there is one
    Init,
    /// Check the step file and the local settings without running anything
    Check {
        #[command(flatten)]
        config: ConfigArgument,
    },
    /// List past runs, newest first
    List {
        /// Print a JSON array instead of a table
        #[arg(long)]
        json: bool,
        #[arg(long, default_value = "20")]
        limit: NonZeroUsize,
    },
    /// Print the log of a commit
    Log {
        #[arg(default_value = "HEAD")]
        commit: String,
        /// Keep the colors of the test output and color the notes
        #[arg(long)]
        color: bool,
    },
    /// Print the result of a commit and exit with 0 (passed), 1 (failed), 2 (error) or 3 (no result)
    Status {
        #[arg(default_value = "HEAD")]
        commit: String,
    },
    /// Show how long steps take, how often they pass and which ones are flaky
    Stats,
    /// Write one HTML file with the newest runs, their logs and the statistics
    Report {
        /// The file to write; only an older report is replaced
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value = "20")]
        limit: NonZeroUsize,
    },
    /// Delete the results and logs of old runs
    Prune {
        /// How many of the newest runs to keep
        #[arg(long)]
        keep: usize,
        /// Only show what would be deleted
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove containers left behind by a killed touchstone-ci
    Clean,
}

#[derive(Args)]
pub struct WatchArguments {
    /// Branch to watch, can be given several times [default: the checked out branch]
    #[arg(long = "branch", value_name = "BRANCH")]
    pub branches: Vec<String>,
    /// When several commits arrive together, test only the newest
    #[arg(long)]
    pub latest_only: bool,
    /// Show a live screen instead of lines
    #[arg(long)]
    pub tui: bool,
    /// Seconds between two looks at the branches
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub interval: u64,
    /// How often a commit is tested again after a docker problem
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(0..=20))]
    pub retries: u32,
    /// Seconds before the first retry, doubled for each further one up to 5 minutes
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..=300))]
    pub retry_wait: u64,
    #[command(flatten)]
    pub jobs: JobsArgument,
    #[command(flatten)]
    pub config: ConfigArgument,
}

#[derive(Args, Clone, Copy)]
pub struct JobsArgument {
    /// How many containers may run at once [default: `jobs` in the local settings, or 1]
    #[arg(long, value_parser = parse_jobs)]
    pub jobs: Option<usize>,
}

fn parse_jobs(text: &str) -> anyhow::Result<usize> {
    let jobs = text.parse()?;
    check_range("jobs", jobs, JOBS_RANGE)?;
    Ok(jobs)
}

#[derive(Args)]
pub struct ConfigArgument {
    /// Step file [default: touchstone-ci.toml in the repository path]
    #[arg(long)]
    pub config: Option<PathBuf>,
}
