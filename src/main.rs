mod cli;
mod commands;
mod config;
mod container;
mod docker;
mod git;
mod local;
mod notify;
mod pipeline;
mod process;
mod report;
mod stop;
mod store;
mod tester;
#[cfg(test)]
mod testing;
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
