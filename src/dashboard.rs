//! The live screen of `watch --tui`: branches with their queue, running steps and results.

mod view;

use crate::parallel::lock;
use crate::progress::{Event, Progress};
use crate::report;
use crate::stop::StopFlag;
use crate::store::{RunRecord, Status};
use anyhow::{Context, Result, ensure};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, Event as TerminalEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use std::collections::VecDeque;
use std::io::{self, IsTerminal};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Also the longest time until a key press is noticed.
const REDRAW_INTERVAL: Duration = Duration::from_millis(200);
const MAX_RESULTS: usize = 200;
const MAX_MESSAGES: usize = 50;

pub struct Dashboard {
    state: Mutex<State>,
}

struct State {
    branches: Vec<Branch>,
    running: Vec<Run>,
    /// Newest first, like the messages.
    results: VecDeque<Finished>,
    messages: VecDeque<String>,
}

struct Branch {
    name: String,
    waiting: usize,
}

struct Run {
    commit: String,
    subject: String,
    started: Instant,
    /// One for each image that is busy right now.
    steps: Vec<RunningStep>,
}

struct RunningStep {
    image: String,
    name: String,
    started: Instant,
}

struct Finished {
    commit: String,
    subject: String,
    status: Status,
    duration_ms: u64,
}

impl Dashboard {
    pub fn new(branches: &[String]) -> Self {
        let branches = branches.iter().map(|name| Branch { name: name.clone(), waiting: 0 }).collect();
        let (running, results, messages) = (Vec::new(), VecDeque::new(), VecDeque::new());
        Self { state: Mutex::new(State { branches, running, results, messages }) }
    }

    /// Draws until `finished` is raised. The keys only raise `stop`, so the screen stays while
    /// the containers are removed.
    pub fn run(&self, stop: &StopFlag, finished: &StopFlag) -> Result<()> {
        let mut terminal = ratatui::try_init().context("cannot take over the terminal")?;
        let result = self.draw_until(&mut terminal, stop, finished);
        ratatui::restore();
        result
    }

    fn draw_until(&self, terminal: &mut DefaultTerminal, stop: &StopFlag, finished: &StopFlag) -> Result<()> {
        while !finished.is_raised() {
            terminal.draw(|frame| view::draw(frame, &lock(&self.state), stop.is_raised()))?;
            if event::poll(REDRAW_INTERVAL)?
                && let TerminalEvent::Key(key) = event::read()?
                && asks_to_stop(key)
            {
                stop.raise();
            }
        }
        Ok(())
    }
}

/// Raw mode turns Ctrl-C into an ordinary key.
fn asks_to_stop(key: KeyEvent) -> bool {
    let is_ctrl_c = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
    key.kind == KeyEventKind::Press && (is_ctrl_c || key.code == KeyCode::Char('q'))
}

pub fn ensure_terminal() -> Result<()> {
    ensure!(io::stdin().is_terminal() && io::stdout().is_terminal(), "`--tui` needs a terminal");
    Ok(())
}

impl Progress for Dashboard {
    fn show(&self, event: Event) {
        lock(&self.state).apply(event);
    }
}

impl State {
    fn apply(&mut self, event: Event) {
        match event {
            Event::Waiting { branch, commits } => {
                if let Some(known) = self.branches.iter_mut().find(|known| known.name == branch) {
                    known.waiting = commits;
                }
            }
            Event::RunStarted(record) => self.running.push(Run {
                commit: record.commit.short().to_owned(),
                subject: report::printable(&record.subject),
                started: Instant::now(),
                steps: Vec::new(),
            }),
            Event::StepStarted { commit, image, step } => {
                if let Some(run) = self.run_of(commit.short()) {
                    let (image, name) = (image.to_owned(), step.to_owned());
                    run.steps.push(RunningStep { image, name, started: Instant::now() });
                }
            }
            Event::StepFinished { commit, step } => {
                if let Some(run) = self.run_of(commit.short()) {
                    run.steps.retain(|running| Some(&running.image) != step.image.as_ref());
                }
            }
            Event::RunFinished(record) => self.finish(record),
            Event::Message(text) | Event::Warning(text) => {
                push_newest(&mut self.messages, report::printable(&text), MAX_MESSAGES);
            }
        }
    }

    fn run_of(&mut self, commit: &str) -> Option<&mut Run> {
        self.running.iter_mut().find(|run| run.commit == commit)
    }

    fn finish(&mut self, record: &RunRecord) {
        let commit = record.commit.short().to_owned();
        self.running.retain(|run| run.commit != commit);
        if let Some(error) = &record.error {
            push_newest(&mut self.messages, report::printable(&format!("{commit}: {error}")), MAX_MESSAGES);
        }
        let finished = Finished {
            commit,
            subject: report::printable(&record.subject),
            status: record.status,
            duration_ms: record.duration_ms,
        };
        push_newest(&mut self.results, finished, MAX_RESULTS);
    }
}

fn push_newest<T>(list: &mut VecDeque<T>, item: T, limit: usize) {
    list.push_front(item);
    list.truncate(limit);
}

#[cfg(test)]
mod tests;
