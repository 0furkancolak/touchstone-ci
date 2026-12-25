//! One line for every finished test. Unlike the results it also keeps repeated tests of a commit.

use super::{RunRecord, StepRecord, Store};
use crate::git::CommitId;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};

const FILE_NAME: &str = "history.jsonl";
/// Beyond this size the older half is dropped.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub commit: CommitId,
    pub steps: Vec<StepRecord>,
}

impl Store {
    pub(super) fn append_history(&self, record: &RunRecord) -> Result<()> {
        let _no_other_writer = self.lock_records()?;
        let path = self.root.join(FILE_NAME);
        let mut file =
            File::options().create(true).append(true).open(&path).context("cannot open the history")?;
        let mut line =
            serde_json::to_string(&BorrowedEntry { commit: &record.commit, steps: &record.steps })?;
        line.push('\n');
        file.write_all(line.as_bytes())?;
        if file.metadata()?.len() > MAX_BYTES { self.drop_older_half() } else { Ok(()) }
    }

    fn drop_older_half(&self) -> Result<()> {
        let path = self.root.join(FILE_NAME);
        let text = fs::read_to_string(&path)?;
        let lines: Vec<_> = text.split_inclusive('\n').collect();
        let unfinished = path.with_extension("jsonl.new");
        fs::write(&unfinished, lines[lines.len() / 2..].concat())?;
        Ok(fs::rename(&unfinished, &path)?)
    }

    /// Oldest first. A line that a crash cut short is left out.
    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        match fs::read_to_string(self.root.join(FILE_NAME)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            text => Ok(text?.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()),
        }
    }
}

#[derive(Serialize)]
struct BorrowedEntry<'a> {
    commit: &'a CommitId,
    steps: &'a [StepRecord],
}
