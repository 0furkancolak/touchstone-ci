use super::*;
use crate::testing::Fixture;
use std::fs;

fn test_one_commit(fixture: &Fixture) -> RunRecord {
    let commit = fixture.commit_file("content");
    let record = fixture.pipeline().test_commit(&commit).unwrap();
    assert_eq!(fixture.runner.running_containers.get(), 0, "containers are always removed");
    let work = fixture.store.root().join("work");
    let left = fs::read_dir(work).map_or(0, Iterator::count);
    assert_eq!(left, 0, "exported files are always removed");
    let saved = fixture.store.runs().unwrap().remove(0).unwrap();
    assert_eq!((saved.commit, saved.status), (record.commit.clone(), record.status));
    record
}

fn log_of(fixture: &Fixture, record: &RunRecord) -> String {
    fs::read_to_string(&fixture.store.log_paths(&record.commit)[0]).unwrap()
}

#[test]
fn passes_when_all_steps_pass() {
    let fixture = Fixture::with_steps(&["pass", "pass"]);
    let record = test_one_commit(&fixture);
    assert_eq!(record.status, Status::Passed);
    assert_eq!(record.steps.len(), 2);
    assert_eq!(*fixture.runner.sources.borrow(), ["content"]);
    assert!(log_of(&fixture, &record).contains("output of pass"));
}

#[test]
fn stops_at_the_first_failed_step() {
    let fixture = Fixture::with_steps(&["pass", "fail", "pass"]);
    let record = test_one_commit(&fixture);
    assert_eq!(record.status, Status::Failed);
    assert_eq!(record.steps[1].exit_code, Some(7));
    assert_eq!(*fixture.runner.scripts.borrow(), ["pass", "fail"]);
}

#[test]
fn stops_after_a_timeout() {
    let fixture = Fixture::with_steps(&["hang", "pass"]);
    assert_eq!(test_one_commit(&fixture).status, Status::TimedOut);
    assert_eq!(*fixture.runner.scripts.borrow(), ["hang"]);
}

#[test]
fn stops_when_interrupted() {
    let fixture = Fixture::with_steps(&["stop", "pass"]);
    assert_eq!(test_one_commit(&fixture).status, Status::Interrupted);
    assert_eq!(*fixture.runner.scripts.borrow(), ["stop"]);
}

#[test]
fn engine_problems_are_errors_not_failures() {
    let fixture = Fixture::with_steps(&["break", "pass"]);
    let record = test_one_commit(&fixture);
    assert_eq!(record.status, Status::Error);
    assert!(log_of(&fixture, &record).contains("the container engine broke"));
}

#[test]
fn half_started_container_is_removed() {
    let fixture = Fixture::with_steps(&["pass"]);
    fixture.runner.refuses_to_start.set(true);
    let record = test_one_commit(&fixture);
    assert_eq!(record.status, Status::Error);
    assert_eq!(record.error.as_deref(), Some("no space for a container"));
}

#[test]
fn second_run_replaces_the_first() {
    let fixture = Fixture::with_steps(&["pass"]);
    let commit = fixture.commit_file("content");
    fixture.pipeline().test_commit(&commit).unwrap();
    let record = fixture.pipeline().test_commit(&commit).unwrap();
    assert_eq!(fixture.store.runs().unwrap().len(), 1);
    assert_eq!(log_of(&fixture, &record).matches("output of pass").count(), 1);
}

fn names_and_results(record: &RunRecord) -> Vec<(&str, Status)> {
    record.steps.iter().map(|step| (step.name.as_str(), step.status)).collect()
}

fn config_with_when(first: &str) -> String {
    let step = |name, run, when| format!("[[steps]]\nname = '{name}'\nrun = '{run}'\nwhen = '{when}'\n");
    let steps = [
        step("first", first, "success"),
        step("second", "pass", "success"),
        step("on failure", "pass", "failure"),
        step("cleanup", "pass", "always"),
    ];
    format!("image = 'fake'\n{}", steps.concat())
}

#[test]
fn steps_can_wait_for_a_failure_or_run_always() {
    let record = test_one_commit(&Fixture::with_config(&config_with_when("fail")));
    assert_eq!(record.status, Status::Failed, "a later step cannot repair the result");
    let expected = [("first", Status::Failed), ("on failure", Status::Passed), ("cleanup", Status::Passed)];
    assert_eq!(names_and_results(&record), expected);

    let record = test_one_commit(&Fixture::with_config(&config_with_when("pass")));
    let expected = [("first", Status::Passed), ("second", Status::Passed), ("cleanup", Status::Passed)];
    assert_eq!(names_and_results(&record), expected);
}

#[test]
fn always_does_not_mean_after_ctrl_c() {
    let record = test_one_commit(&Fixture::with_config(&config_with_when("stop")));
    assert_eq!(names_and_results(&record), [("first", Status::Interrupted)]);
}

#[test]
fn steps_can_depend_on_changed_files() {
    let step = |path| format!("[[steps]]\nname = '{path}'\nrun = 'pass'\nchanged = ['{path}']\n");
    let steps = [step("file.txt"), step("file"), step("docs")].concat();
    let fixture = Fixture::with_config(&format!("image = 'fake'\n{steps}"));
    let record = test_one_commit(&fixture);
    let expected = [("file.txt", Status::Passed), ("file", Status::Skipped), ("docs", Status::Skipped)];
    assert_eq!(names_and_results(&record), expected);
    assert_eq!(record.status, Status::Passed);
}

#[test]
fn every_image_gets_its_own_job() {
    let steps = "[[steps]]\nname = 'a'\nrun = 'pass'\n";
    let mut fixture = Fixture::with_config(&format!("images = ['one', 'refused', 'three']\n{steps}"));
    fixture.slots = crate::parallel::Slots::new(4);
    let record = test_one_commit(&fixture);
    let results: Vec<_> = record.images.iter().map(|image| (image.image.as_str(), image.status)).collect();
    assert_eq!(results, [("one", Status::Passed), ("refused", Status::Error), ("three", Status::Passed)]);
    assert_eq!(record.status, Status::Error);
    assert_eq!(record.error.as_deref(), Some("no space for a container"));
    assert_eq!(fixture.store.log_paths(&record.commit).len(), 3);
}

#[test]
fn failed_test_outweighs_a_docker_problem() {
    let steps = "[[steps]]\nname = 'a'\nrun = 'fail'\n";
    let fixture = Fixture::with_config(&format!("images = ['refused', 'two']\n{steps}"));
    assert_eq!(test_one_commit(&fixture).status, Status::Failed);
}

#[test]
fn artifacts_are_kept_even_after_a_failure() {
    let step = "[[steps]]\nname = 'a'\nrun = 'fail'\nartifacts = ['missing', 'out/report.txt']\n";
    let fixture = Fixture::with_config(&format!("image = 'fake'\n{step}"));
    let record = test_one_commit(&fixture);
    assert_eq!(record.status, Status::Failed);
    let kept = fixture.store.artifacts_dir(&record.commit, 0).join("out/report.txt");
    assert_eq!(fs::read_to_string(kept).unwrap(), "report");
    assert!(log_of(&fixture, &record).contains("artifact missing was not kept"));
}

#[test]
fn full_disk_is_a_failure_with_a_reason() {
    let fixture = Fixture::with_steps(&["fill", "pass"]);
    let record = test_one_commit(&fixture);
    assert_eq!(record.status, Status::Failed);
    assert!(log_of(&fixture, &record).contains("limits.disk_mb"));
}
