//! What happens during a run, separate from how it is shown.

use crate::git::CommitId;
use crate::report;
use crate::store::{RunRecord, StepRecord};

pub enum Event<'a> {
    /// How many commits of a branch have no result yet.
    Waiting {
        branch: &'a str,
        commits: usize,
    },
    RunStarted(&'a RunRecord),
    StepStarted {
        commit: &'a CommitId,
        image: &'a str,
        step: &'a str,
    },
    StepFinished {
        commit: &'a CommitId,
        step: &'a StepRecord,
    },
    RunFinished(&'a RunRecord),
    Message(String),
    Warning(String),
}

pub trait Progress: Sync {
    fn show(&self, event: Event);
}

/// Lines on stdout, warnings on stderr.
pub struct PlainProgress {
    pub labels: Labels,
}

/// Whether a line has to say which commit and image it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Labels {
    Hidden,
    Shown,
}

impl PlainProgress {
    fn label(&self, commit: &CommitId, image: Option<&str>) -> String {
        match (self.labels, image) {
            (Labels::Hidden, _) => String::new(),
            (Labels::Shown, Some(image)) => format!("[{} {image}] ", commit.short()),
            (Labels::Shown, None) => format!("[{}] ", commit.short()),
        }
    }
}

impl Progress for PlainProgress {
    fn show(&self, event: Event) {
        match event {
            Event::Waiting { .. } => {}
            Event::RunStarted(record) => report::say(&report::run_started(record)),
            Event::StepStarted { commit, image, step } => {
                report::say(&format!("  {}{step}: running", self.label(commit, Some(image))));
            }
            Event::StepFinished { commit, step } => {
                let label = self.label(commit, step.image.as_deref());
                report::say(&format!("  {label}{}", report::step_finished(step)));
            }
            Event::RunFinished(record) => {
                let label = self.label(&record.commit, None);
                report::say(&format!(
                    "{label}{}{}",
                    report::run_finished(record),
                    report::image_summary(record)
                ));
            }
            Event::Message(text) => report::say(&text),
            Event::Warning(text) => report::warn(&text),
        }
    }
}
