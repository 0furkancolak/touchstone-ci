use super::{Finished, Run, State};
use crate::report;
use crate::store::{Status, milliseconds};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use std::time::Instant;

const BORDER_LINES: usize = 2;
const MESSAGE_LINES: usize = 3;
const MIN_RUNNING_LINES: usize = 3;

pub fn draw(frame: &mut Frame, state: &State, is_stopping: bool) {
    let running: Vec<Line> = state.running.iter().flat_map(run_lines).collect();
    let [branches_area, running_area, results_area, messages_area, help_area] = Layout::vertical([
        height(state.branches.len()),
        height(running.len().max(MIN_RUNNING_LINES)),
        Constraint::Min(3),
        height(MESSAGE_LINES),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    let branches = state.branches.iter().map(|branch| {
        let queue = if branch.waiting == 0 { "up to date".green() } else { waiting(branch.waiting) };
        Line::from(vec![format!("{:<24} ", branch.name).into(), queue])
    });
    draw_box(frame, branches_area, "Branches", branches.collect());
    draw_box(frame, running_area, "Running", running);
    draw_box(frame, results_area, "Results", state.results.iter().map(result_line).collect());
    draw_box(
        frame,
        messages_area,
        "Messages",
        state.messages.iter().map(|text| text.as_str().into()).collect(),
    );
    let help = if is_stopping { "stopping, removing containers..." } else { "q or Ctrl-C stops" };
    frame.render_widget(Line::from(help).dim(), help_area);
}

fn height(lines: usize) -> Constraint {
    Constraint::Length(u16::try_from(lines + BORDER_LINES).unwrap_or(u16::MAX))
}

fn waiting(commits: usize) -> Span<'static> {
    format!("{commits} commit(s) without result").yellow()
}

fn draw_box(frame: &mut Frame, area: Rect, title: &str, lines: Vec<Line>) {
    frame.render_widget(Paragraph::new(lines).block(Block::bordered().title(title)), area);
}

fn run_lines(run: &Run) -> Vec<Line<'_>> {
    let mut lines = vec![Line::from(vec![
        run.commit.as_str().bold(),
        format!(" {:>7} {}", elapsed(run.started), run.subject).into(),
    ])];
    for step in &run.steps {
        lines.push(format!("  {:>7} {} ({})", elapsed(step.started), step.name, step.image).into());
    }
    lines
}

fn result_line(finished: &Finished) -> Line<'_> {
    let color = match finished.status {
        Status::Passed => Color::Green,
        Status::Failed | Status::TimedOut | Status::Error => Color::Red,
        Status::Running | Status::Interrupted | Status::Skipped => Color::Yellow,
    };
    Line::from(vec![
        finished.commit.as_str().bold(),
        format!(" {:<11} ", finished.status.name()).fg(color),
        format!("{:>7} {}", report::duration(finished.duration_ms), finished.subject).into(),
    ])
}

fn elapsed(started: Instant) -> String {
    report::duration(milliseconds(started.elapsed()))
}
