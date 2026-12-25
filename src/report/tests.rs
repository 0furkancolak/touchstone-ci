use super::*;
use crate::testing::commit_id;

fn record() -> RunRecord {
    let step = |name: &str, status, exit_code| StepRecord {
        name: name.to_owned(),
        status,
        image: None,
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
        images: Vec::new(),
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

#[test]
fn several_images_are_summarized() {
    let image =
        |name: &str, status| ImageRecord { image: name.to_owned(), status, duration_ms: 1_000, error: None };
    let mut record = record();
    record.images = vec![image("rust:1.89", Status::Passed), image("rust:1.90", Status::Failed)];
    record.steps[1].image = Some("rust:1.90".to_owned());
    assert_eq!(image_summary(&record), "\n  rust:1.89: passed in 1.0s\n  rust:1.90: failed in 1.0s");
    assert!(run_list(&[record], 0).contains("[step: test in rust:1.90]"));
}

#[test]
fn only_color_codes_survive_in_a_colored_log() {
    let shown =
        colored("\u{1b}[1;32mok\u{1b}[0m \u{1b}[2J \u{1b}]0;title\u{7} \u{1b}[31\n[touchstone-ci] step: a\n");
    let expected = "\u{1b}[1;32mok\u{1b}[0m \u{fffd}[2J \u{fffd}]0;title\u{fffd} \u{fffd}[31\n\
                    \u{1b}[0m\u{1b}[36m[touchstone-ci] step: a\u{1b}[0m\n\u{1b}[0m";
    assert_eq!(shown, expected);
}
