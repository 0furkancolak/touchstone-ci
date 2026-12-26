mod artifacts;
mod cli;
mod commands;
mod config;
mod container;
mod dashboard;
mod docker;
mod git;
#[cfg(windows)]
mod git_modes;
mod html;
mod init;
mod local;
mod notify;
mod parallel;
mod pipeline;
mod process;
mod progress;
mod report;
mod resolved_path;
mod stats;
mod stop;
mod store;
mod tester;
#[cfg(test)]
mod testing;
mod upload;
mod watch;

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments = cli::Arguments::parse();
    commands::execute(arguments).unwrap_or_else(|error| {
        eprintln!("error: {error:#}");
        ExitCode::from(commands::EXIT_ERROR)
    })
}
