use super::*;
use crate::testing::Fixture;
use std::fs;

fn test_one_commit(fixture: &Fixture) -> RunRecord {
    let commit = fixture.commit_file("content");
    let record = fixture.pipeline().test_commit(&commit).unwrap();
    assert_eq!(fixture.runner.running_containers.get(), 0, "containers are always removed");
    assert!(!fixture.store.root().join("work").exists(), "exported files are always removed");
    let saved = fixture.store.runs().unwrap().remove(0).unwrap();
    assert_eq!((saved.commit, saved.status), (record.commit.clone(), record.status));
    record
}

fn log_of(fixture: &Fixture, record: &RunRecord) -> String {
    fs::read_to_string(fixture.store.log_path(&record.commit)).unwrap()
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
