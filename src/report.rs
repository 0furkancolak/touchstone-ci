//! Text for people: progress lines, the run list and log output.

use crate::store::{ImageRecord, RunRecord, Status, StepRecord};
use anyhow::Result;
use std::io::{self, ErrorKind, Write};

/// A program that never ends its line must not fill the memory.
const MAX_LIVE_LINE_BYTES: usize = 64 * 1024;
/// Marks the lines of a log that do not come from a step.
pub const NOTE_PREFIX: &str = "[touchstone-ci]";
const COLOR_NOTE: &str = "\u{1b}[36m";
const COLOR_RESET: &str = "\u{1b}[0m";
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
    write_answer(&printable(text))
}

fn write_answer(text: &str) -> Result<()> {
    match io::stdout().write_all(text.as_bytes()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(()),
    }
}

/// Commit subjects and test output are not trusted: control characters could rewrite the terminal.
pub fn printable(text: &str) -> String {
    text.replace("\r\n", "\n").chars().map(printable_char).collect()
}

fn printable_char(character: char) -> char {
    let is_harmless = !character.is_control() || matches!(character, '\n' | '\t');
    if is_harmless { character } else { '\u{fffd}' }
}

/// Prints a log with the colors of the test output and colored notes.
pub fn print_colored(log: &str) -> Result<()> {
    // The console of Windows only understands colors once a program asks for it. A file gets them
    // in any case.
    #[cfg(windows)]
    ratatui::crossterm::ansi_support::supports_ansi();
    write_answer(&colored(log))
}

fn colored(log: &str) -> String {
    let mut text = String::new();
    for line in log.replace("\r\n", "\n").split_inclusive('\n') {
        if line.starts_with(NOTE_PREFIX) {
            let content = printable(line.trim_end_matches('\n'));
            text += &format!("{COLOR_RESET}{COLOR_NOTE}{content}{COLOR_RESET}\n");
        } else {
            text += &with_colors_only(line);
        }
    }
    text + COLOR_RESET
}

/// Color codes only change the look of the text after them. Every other control sequence could
/// move the cursor or talk to the terminal.
fn with_colors_only(line: &str) -> String {
    let mut text = String::new();
    let mut rest = line;
    while let Some(character) = rest.chars().next() {
        let length = color_code_length(rest).unwrap_or(0);
        if length > 0 {
            text += &rest[..length];
            rest = &rest[length..];
        } else {
            text.push(printable_char(character));
            rest = &rest[character.len_utf8()..];
        }
    }
    text
}

/// `ESC [`, digits and semicolons, `m`.
fn color_code_length(text: &str) -> Option<usize> {
    let parameters = text.strip_prefix("\u{1b}[")?;
    let end = parameters.find(|c: char| !c.is_ascii_digit() && c != ';')?;
    parameters[end..].starts_with('m').then_some("\u{1b}[".len() + end + 1)
}

pub fn run_started(record: &RunRecord) -> String {
    format!("{} {}", record.commit.short(), record.subject)
}

pub fn run_finished(record: &RunRecord) -> String {
    result_line(record.status, record.duration_ms, record.error.as_deref())
}

/// The same line for one image, which is the last line of its log.
pub fn image_finished(image: &ImageRecord) -> String {
    result_line(image.status, image.duration_ms, image.error.as_deref())
}

fn result_line(status: Status, duration_ms: u64, error: Option<&str>) -> String {
    let summary = format!("result: {} in {}", status.name(), duration(duration_ms));
    match error {
        Some(error) => format!("{summary}: {error}"),
        None => summary,
    }
}

/// One more line per image, or nothing if there is only one.
pub fn image_summary(record: &RunRecord) -> String {
    if !record.has_several_images() {
        return String::new();
    }
    let line = |image: &ImageRecord| {
        format!("\n  {}: {} in {}", image.image, image.status.name(), duration(image.duration_ms))
    };
    record.images.iter().map(line).collect()
}

pub fn run_status(record: &RunRecord) -> String {
    let result = match record.status {
        Status::Running => "result: running".to_owned(),
        _ => run_finished(record),
    };
    format!("{}{}\n{result}{}\n", run_started(record), stopped_at(record), image_summary(record))
}

pub fn step_finished(step: &StepRecord) -> String {
    if step.status == Status::Skipped {
        return format!("{}: skipped, nothing it cares about has changed", step.name);
    }
    let summary = format!("{}: {} in {}", step.name, step.status.name(), duration(step.duration_ms));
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
            record.status.name(),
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
    let Some(step) = record.steps.iter().find(|step| !step.status.is_fine()) else {
        return String::new();
    };
    match &step.image {
        Some(image) if record.has_several_images() => format!(" [step: {} in {image}]", step.name),
        _ => format!(" [step: {}]", step.name),
    }
}

pub fn duration(milliseconds: u64) -> String {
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
