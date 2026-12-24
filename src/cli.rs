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
    /// Wait for new commits on a branch and test each of them
    Watch {
        /// Branch to watch [default: the checked out branch]
        #[arg(long)]
        branch: Option<String>,
        /// Seconds between two looks at the branch
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u64).range(1..=3600))]
        interval: u64,
        #[command(flatten)]
        config: ConfigArgument,
    },
    /// Test one commit now
    Run {
        #[arg(default_value = "HEAD")]
        commit: String,
        #[command(flatten)]
        config: ConfigArgument,
        /// Also show the output of the steps while they run
        #[arg(long)]
        follow: bool,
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
    },
    /// Print the result of a commit and exit with 0 (passed), 1 (failed), 2 (error) or 3 (no result)
    Status {
        #[arg(default_value = "HEAD")]
        commit: String,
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
pub struct ConfigArgument {
    /// Step file [default: touchstone-ci.toml in the repository path]
    #[arg(long)]
    pub config: Option<PathBuf>,
}
