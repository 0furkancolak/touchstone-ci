use super::*;
use crate::store::StepRecord;
use crate::testing::Fixture;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn screen(dashboard: &Dashboard, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| view::draw(frame, &lock(&dashboard.state), false)).unwrap();
    terminal.backend().to_string()
}

fn started_run(subject: &str) -> (Dashboard, RunRecord) {
    let fixture = Fixture::with_steps(&["pass"]);
    let commit = fixture.commit_file("content");
    let record = fixture.store.begin_run(&commit, subject.to_owned()).unwrap();
    let dashboard = Dashboard::new(&["main".to_owned(), "release".to_owned()]);
    dashboard.show(Event::Waiting { branch: "release", commits: 3 });
    dashboard.show(Event::RunStarted(&record));
    dashboard.show(Event::StepStarted { commit: &commit, image: "rust:1", step: "build" });
    (dashboard, record)
}

#[test]
fn shows_queue_and_running_step() {
    let (dashboard, _) = started_run("Fix the parser");
    let screen = screen(&dashboard, 80, 24);
    for expected in ["main", "up to date", "3 commit(s) without result", "Fix the parser", "build (rust:1)"] {
        assert!(screen.contains(expected), "{expected} is not in\n{screen}");
    }
}

#[test]
fn finished_run_moves_to_the_results() {
    let (dashboard, mut record) = started_run("Bad \u{1b}[2J subject");
    let step = StepRecord {
        name: "build".to_owned(),
        image: Some("rust:1".to_owned()),
        status: Status::Failed,
        exit_code: Some(1),
        duration_ms: 1_000,
    };
    dashboard.show(Event::StepFinished { commit: &record.commit, step: &step });
    record.status = Status::Error;
    record.error = Some("docker is gone".to_owned());
    dashboard.show(Event::RunFinished(&record));

    let screen = screen(&dashboard, 80, 24);
    assert!(screen.contains("error") && screen.contains("docker is gone"), "{screen}");
    assert!(!screen.contains("build (rust:1)") && !screen.contains('\u{1b}'), "{screen}");
    assert!(lock(&dashboard.state).running.is_empty());
}

#[test]
fn small_terminals_do_not_break_the_screen() {
    let (dashboard, _) = started_run("subject");
    for (width, height) in [(1, 1), (10, 3), (200, 5)] {
        screen(&dashboard, width, height);
    }
}

#[test]
fn lists_do_not_grow_without_end() {
    let dashboard = Dashboard::new(&[]);
    for number in 0..MAX_MESSAGES + 5 {
        dashboard.show(Event::Message(number.to_string()));
    }
    assert_eq!(lock(&dashboard.state).messages.len(), MAX_MESSAGES);
}
