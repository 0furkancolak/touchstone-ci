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
    },
    /// List past runs, newest first
    List {
        #[arg(long, default_value = "20")]
        limit: NonZeroUsize,
    },
    /// Print the log of a commit
    Log {
        #[arg(default_value = "HEAD")]
        commit: String,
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
