use super::*;
use crate::testing::commit_id;

fn record() -> RunRecord {
    let step = |name: &str, status, exit_code| StepRecord {
        name: name.to_owned(),
        status,
        exit_code: Some(exit_code),
        duration_ms: 1_250,
    };
    RunRecord {
        commit: commit_id(&"a".repeat(40)),
        subject: "Fix the parser".to_owned(),
        status: Status::Failed,
        started_at_unix_ms: 1_000,
        duration_ms: 125_000,
        error: None,
        steps: vec![step("build", Status::Passed, 0), step("test", Status::Failed, 3)],
    }
}

#[test]
fn list_shows_result_age_and_failed_step() {
    let list = run_list(&[record()], 1_000 + 2 * SECONDS_PER_HOUR * 1000);
    let row = list.lines().nth(1).unwrap();
    assert_eq!(row, "aaaaaaaaaa  failed          2m05s        2h  Fix the parser [step: test]");
    assert_eq!(run_list(&[], 0), "no runs yet\n");
}

#[test]
fn failed_step_shows_its_exit_code() {
    let steps = record().steps;
    assert_eq!(step_finished(&steps[0]), "build: passed in 1.2s");
    assert_eq!(step_finished(&steps[1]), "test: failed in 1.2s (exit code 3)");
}

#[test]
fn control_characters_do_not_reach_the_terminal() {
    assert_eq!(printable("a\tb\r\n\u{1b}[2Jc\u{9b}d\n"), "a\tb\n\u{fffd}[2Jc\u{fffd}d\n");
}
