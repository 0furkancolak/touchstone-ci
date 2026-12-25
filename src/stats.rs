//! Looks at the history of all tests: how long steps take and which ones are flaky.

use crate::git::CommitId;
use crate::report;
use crate::store::{HistoryEntry, Status};
use std::collections::{BTreeMap, BTreeSet};

/// The trend compares this many newest runs with as many before them.
const TREND_RUNS: usize = 10;
/// Fewer runs would only show chance.
const MIN_TREND_RUNS: usize = 3;

/// The same step in another image is another step.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StepKey {
    name: String,
    image: Option<String>,
}

#[derive(Default)]
struct StepHistory {
    /// Durations of the passed runs, oldest first. Failed ones often end early.
    passed_ms: Vec<u64>,
    runs: usize,
    results: BTreeMap<String, BTreeSet<Verdict>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Verdict {
    Good,
    Bad,
}

pub struct StepStats {
    pub name: String,
    pub image: Option<String>,
    pub runs: usize,
    pub passed: usize,
    pub median_ms: Option<u64>,
    /// Change of the median duration in percent.
    pub trend_percent: Option<i64>,
    /// Commits on which the step both passed and failed.
    pub flaky_commits: Vec<CommitId>,
}

pub fn collect(history: &[HistoryEntry]) -> Vec<StepStats> {
    let mut steps: BTreeMap<StepKey, StepHistory> = BTreeMap::new();
    for entry in history {
        for step in &entry.steps {
            let verdict = match step.status {
                Status::Passed => Verdict::Good,
                Status::Failed | Status::TimedOut => Verdict::Bad,
                _ => continue,
            };
            let key = StepKey { name: step.name.clone(), image: step.image.clone() };
            let step_history = steps.entry(key).or_default();
            step_history.runs += 1;
            step_history.results.entry(entry.commit.to_string()).or_default().insert(verdict);
            if verdict == Verdict::Good {
                step_history.passed_ms.push(step.duration_ms);
            }
        }
    }
    steps.into_iter().map(|(key, history)| summarize(key, history)).collect()
}

fn summarize(key: StepKey, history: StepHistory) -> StepStats {
    let is_flaky = |verdicts: &BTreeSet<Verdict>| verdicts.len() > 1;
    let flaky = history.results.into_iter().filter(|(_, verdicts)| is_flaky(verdicts));
    StepStats {
        name: key.name,
        image: key.image,
        runs: history.runs,
        passed: history.passed_ms.len(),
        median_ms: median(&history.passed_ms),
        trend_percent: trend_percent(&history.passed_ms),
        flaky_commits: flaky.filter_map(|(commit, _)| CommitId::try_from(commit).ok()).collect(),
    }
}

fn median(values: &[u64]) -> Option<u64> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.get(sorted.len() / 2).copied()
}

fn trend_percent(durations: &[u64]) -> Option<i64> {
    let compared = TREND_RUNS.min(durations.len() / 2);
    if compared < MIN_TREND_RUNS {
        return None;
    }
    let (older, newest) = durations.split_at(durations.len() - compared);
    let before = i64::try_from(median(&older[older.len() - compared..])?).ok()?;
    let now = i64::try_from(median(newest)?).ok()?;
    (before > 0).then(|| (now - before) * 100 / before)
}

pub fn table(stats: &[StepStats]) -> String {
    if stats.is_empty() {
        return "no finished runs yet\n".to_owned();
    }
    let titles: Vec<_> = stats.iter().map(title).collect();
    let width = titles.iter().map(|title| title.chars().count()).max().unwrap_or(0).max(4);
    let mut table =
        format!("{:<width$}  {:>5}  {:>6}  {:>8}  {:>6}\n", "STEP", "RUNS", "PASSED", "MEDIAN", "TREND");
    for (title, step) in titles.iter().zip(stats) {
        let passed = format!("{}%", step.passed * 100 / step.runs);
        let median = step.median_ms.map_or_else(|| "-".to_owned(), report::duration);
        let trend = step.trend_percent.map_or_else(|| "-".to_owned(), |percent| format!("{percent:+}%"));
        table += &format!("{title:<width$}  {:>5}  {passed:>6}  {median:>8}  {trend:>6}\n", step.runs);
    }
    table + &flaky_list(stats)
}

fn flaky_list(stats: &[StepStats]) -> String {
    let mut list = String::new();
    for step in stats.iter().filter(|step| !step.flaky_commits.is_empty()) {
        let commits: Vec<_> = step.flaky_commits.iter().map(CommitId::short).collect();
        list += &format!("  {}: {}\n", title(step), commits.join(" "));
    }
    if list.is_empty() {
        list
    } else {
        format!("\nflaky, both passed and failed on the same commit:\n{list}")
    }
}

pub fn title(step: &StepStats) -> String {
    match &step.image {
        Some(image) => format!("{} ({image})", step.name),
        None => step.name.clone(),
    }
}

#[cfg(test)]
mod tests;
