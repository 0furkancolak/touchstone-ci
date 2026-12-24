//! Text for people: progress lines, the run list and log output.

use crate::store::{RunRecord, Status, StepRecord};
use anyhow::Result;
use std::io::{self, ErrorKind, Write};

/// A program that never ends its line must not fill the memory.
const MAX_LIVE_LINE_BYTES: usize = 64 * 1024;
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 60 * SECONDS_PER_MINUTE;
const SECONDS_PER_DAY: u64 = 24 * SECONDS_PER_HOUR;

/// Prints a progress line. A closed terminal must not stop a run before its cleanup,
/// so write errors are ignored.
pub fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{}", printable(line));
}

pub fn warn(line: &str) {
    let _ = writeln!(io::stderr(), "warning: {}", printable(line));
}

/// Shows step output while it is produced. Works line by line, because output arrives in pieces
/// that can end in the middle of a character.
#[derive(Default)]
pub struct LiveOutput {
    unfinished_line: Vec<u8>,
}

impl LiveOutput {
    pub fn show(&mut self, bytes: &[u8]) {
        self.unfinished_line.extend_from_slice(bytes);
        let last_line_end = self.unfinished_line.iter().rposition(|byte| *byte == b'\n');
        if let Some(end) = last_line_end {
            let rest = self.unfinished_line.split_off(end + 1);
            self.finish_line();
            self.unfinished_line = rest;
        } else if self.unfinished_line.len() > MAX_LIVE_LINE_BYTES {
            self.finish_line();
        }
    }

    pub fn finish_line(&mut self) {
        if !self.unfinished_line.is_empty() {
            let text = String::from_utf8_lossy(&self.unfinished_line);
            let line_end = if text.ends_with("\r\n") { "\r\n" } else { "\n" };
            say(text.strip_suffix(line_end).unwrap_or(&text));
            self.unfinished_line.clear();
        }
    }
}

/// Prints a whole answer. `touchstone-ci log | head` closing the pipe early is not an error.
pub fn print(text: &str) -> Result<()> {
    match io::stdout().write_all(printable(text).as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}

/// Commit subjects and test output are not trusted: control characters could rewrite the terminal.
fn printable(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    text.chars().map(|c| if c.is_control() && !matches!(c, '\n' | '\t') { '\u{fffd}' } else { c }).collect()
}

pub fn run_started(record: &RunRecord) -> String {
    format!("{} {}", record.commit.short(), record.subject)
}

pub fn run_finished(record: &RunRecord) -> String {
    let summary = format!("result: {} in {}", status_name(record.status), duration(record.duration_ms));
    match &record.error {
        Some(error) => format!("{summary}: {error}"),
        None => summary,
    }
}

pub fn run_status(record: &RunRecord) -> String {
    let result = match record.status {
        Status::Running => "result: running".to_owned(),
        _ => run_finished(record),
    };
    format!("{}{}\n{result}\n", run_started(record), stopped_at(record))
}

pub fn step_finished(step: &StepRecord) -> String {
    let summary = format!("{}: {} in {}", step.name, status_name(step.status), duration(step.duration_ms));
    match step.exit_code {
        Some(code) if step.status == Status::Failed => format!("{summary} (exit code {code})"),
        _ => summary,
    }
}

pub fn run_list(records: &[RunRecord], now_unix_ms: u64) -> String {
    if records.is_empty() {
        return "no runs yet\n".to_owned();
    }
    let mut list = format!("{:<10}  {:<11}  {:>8}  {:>8}  SUBJECT\n", "COMMIT", "RESULT", "TIME", "AGE");
    for record in records {
        list += &format!(
            "{:<10}  {:<11}  {:>8}  {:>8}  {}{}\n",
            record.commit.short(),
            status_name(record.status),
            run_time(record),
            age(now_unix_ms.saturating_sub(record.started_at_unix_ms) / 1000),
            record.subject,
            stopped_at(record),
        );
    }
    list
}

/// The duration is known only at the end; until then the age column tells how long it has been.
fn run_time(record: &RunRecord) -> String {
    match record.status {
        Status::Running => "-".to_owned(),
        _ => duration(record.duration_ms),
    }
}

fn stopped_at(record: &RunRecord) -> String {
    let unsuccessful = record.steps.iter().find(|step| step.status != Status::Passed);
    unsuccessful.map_or_else(String::new, |step| format!(" [step: {}]", step.name))
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Running => "running",
        Status::Passed => "passed",
        Status::Failed => "failed",
        Status::TimedOut => "timed out",
        Status::Interrupted => "interrupted",
        Status::Error => "error",
    }
}

fn duration(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    if seconds < SECONDS_PER_MINUTE {
        format!("{seconds}.{}s", milliseconds % 1000 / 100)
    } else {
        format!("{}m{:02}s", seconds / SECONDS_PER_MINUTE, seconds % SECONDS_PER_MINUTE)
    }
}

fn age(seconds: u64) -> String {
    match seconds {
        0..SECONDS_PER_MINUTE => format!("{seconds}s"),
        SECONDS_PER_MINUTE..SECONDS_PER_HOUR => format!("{}m", seconds / SECONDS_PER_MINUTE),
        SECONDS_PER_HOUR..SECONDS_PER_DAY => format!("{}h", seconds / SECONDS_PER_HOUR),
        _ => format!("{}d", seconds / SECONDS_PER_DAY),
    }
}

#[cfg(test)]
mod tests;
