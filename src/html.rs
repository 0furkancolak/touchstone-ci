//! One HTML file with the newest results. It has no scripts and loads nothing, so it can be
//! opened from disk or sent to somebody.

use crate::report;
use crate::stats::{self, StepStats};
use crate::store::{ImageRecord, RunRecord, StepRecord};
use anyhow::{Context, Result, ensure};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

/// Shows that a file comes from here and may be replaced.
const GENERATOR: &str = r#"<meta name="generator" content="touchstone-ci">"#;
/// The marker is at the start, so a large foreign file is not read completely.
const MARKER_SEARCH_BYTES: u64 = 512;
const STYLE: &str = "body{font:15px system-ui,sans-serif;max-width:70em;margin:2em auto;padding:0 1em;\
color:#222;background:#fff}table{border-collapse:collapse;width:100%}td,th{text-align:left;padding:.3em .6em;\
border-bottom:1px solid #ddd}pre{background:#f4f4f4;padding:.8em;overflow:auto;max-height:30em}\
summary{cursor:pointer;padding:.4em 0}.passed{color:#176f2c}.failed,.timed-out,.error{color:#b3261e}\
@media(prefers-color-scheme:dark){body{color:#ddd;background:#181818}pre{background:#242424}\
td,th{border-color:#444}.passed{color:#6fcf87}.failed,.timed-out,.error{color:#ff8a80}}";

pub struct ReportedRun {
    pub record: RunRecord,
    /// The end of the log of each image.
    pub logs: Vec<String>,
}

pub fn page(runs: &[ReportedRun], stats: &[StepStats]) -> String {
    let runs: String = runs.iter().map(run_section).collect();
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">{GENERATOR}\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>touchstone-ci report</title>\
         <style>{STYLE}</style></head>\n<body><h1>touchstone-ci report</h1>\n\
         <h2>Runs</h2>\n{runs}<h2>Steps</h2>\n<pre>{}</pre>\n</body></html>\n",
        escape(&stats::table(stats))
    )
}

fn run_section(run: &ReportedRun) -> String {
    let record = &run.record;
    let steps: String = record.steps.iter().map(step_row).collect();
    let logs: String =
        run.logs.iter().enumerate().map(|(index, log)| log_section(record.images.get(index), log)).collect();
    format!(
        "<details><summary><code>{}</code> {} {} in {}</summary>\n{}\
         <table><tr><th>Step</th><th>Image</th><th>Result</th><th>Time</th></tr>\n{steps}</table>\n{logs}</details>\n",
        record.commit.short(),
        escape(&record.subject),
        status(record.status),
        report::duration(record.duration_ms),
        record.error.as_ref().map_or_else(String::new, |error| format!("<p>{}</p>\n", escape(error))),
    )
}

fn step_row(step: &StepRecord) -> String {
    format!(
        "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
        escape(&step.name),
        escape(step.image.as_deref().unwrap_or("")),
        status(step.status),
        report::duration(step.duration_ms)
    )
}

fn log_section(image: Option<&ImageRecord>, log: &str) -> String {
    let title = image.map_or("log", |image| image.image.as_str());
    format!("<h4>{}</h4><pre>{}</pre>\n", escape(title), escape(log))
}

fn status(status: crate::store::Status) -> String {
    let name = status.name();
    format!("<b class=\"{}\">{name}</b>", name.replace(' ', "-"))
}

/// Subjects and logs come from commits and must stay text.
fn escape(text: &str) -> String {
    let text = report::printable(text);
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Replaces an older report, but no other file.
pub fn write(path: &Path, page: &str) -> Result<()> {
    if path.exists() {
        let mut start = Vec::new();
        File::open(path)?.take(MARKER_SEARCH_BYTES).read_to_end(&mut start)?;
        let is_report = String::from_utf8_lossy(&start).contains(GENERATOR);
        ensure!(is_report, "{} exists and is not a touchstone-ci report", path.display());
    }
    fs::write(path, page).with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests;
