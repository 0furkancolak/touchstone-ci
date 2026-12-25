use super::*;
use crate::tester::RetryPolicy;
use crate::testing::Fixture;

fn poll(fixture: &Fixture) -> BranchState {
    poll_with(fixture, Backlog::TestAll)
}

fn poll_with(fixture: &Fixture, backlog: Backlog) -> BranchState {
    let tester =
        Tester { pipeline: fixture.pipeline(), retry: RetryPolicy::NEVER, notifier: None, keep: None };
    Watcher { tester, branches: Vec::new(), backlog, workers: 1, claims: Claims::default() }
        .poll("main")
        .unwrap()
}

fn tested_sources(fixture: &Fixture) -> Vec<String> {
    fixture.runner.sources.take()
}

#[test]
fn first_look_only_remembers_the_position() {
    let fixture = Fixture::with_steps(&["pass"]);
    let tip = fixture.commit_file("old");
    poll(&fixture);
    assert!(tested_sources(&fixture).is_empty());
    assert_eq!(fixture.store.last_seen("main").unwrap(), Some(tip));
}

#[test]
fn every_new_commit_is_tested_once_in_order() {
    let fixture = Fixture::with_steps(&["fail"]);
    poll(&fixture);
    for content in ["one", "two", "three"] {
        fixture.commit_file(content);
    }
    poll(&fixture);
    poll(&fixture);
    assert_eq!(tested_sources(&fixture), ["one", "two", "three"]);
}

#[test]
fn commits_on_other_branches_are_ignored() {
    let fixture = Fixture::with_steps(&["pass"]);
    poll(&fixture);
    fixture.files.git(&["checkout", "--quiet", "-b", "other"]);
    fixture.commit_file("elsewhere");
    poll(&fixture);
    assert!(tested_sources(&fixture).is_empty());
}

#[test]
fn interrupted_batch_continues_later() {
    let mut fixture = Fixture::with_steps(&["pass"]);
    poll(&fixture);
    fixture.commit_file("one");
    let one = fixture.repository.branch_tip("main").unwrap().unwrap();
    fixture.pipeline().test_commit(&one).unwrap();
    fixture.commit_file("two");
    fixture.commit_file("three");

    fixture.config.steps[0].run = "stop".to_owned();
    poll(&fixture);
    assert_eq!(tested_sources(&fixture), ["one", "two"]);

    fixture.runner.stop = Default::default();
    fixture.config.steps[0].run = "pass".to_owned();
    poll(&fixture);
    assert_eq!(tested_sources(&fixture), ["two", "three"], "one has a result, two was cut short");
}

#[test]
fn deleted_branch_can_come_back() {
    let fixture = Fixture::with_steps(&["pass"]);
    poll(&fixture);
    fixture.commit_file("one");
    fixture.files.git(&["branch", "--move", "main", "away"]);
    assert_eq!(poll(&fixture), BranchState::Missing);
    fixture.files.git(&["branch", "--move", "away", "main"]);
    assert_eq!(poll(&fixture), BranchState::Present);
    assert_eq!(tested_sources(&fixture), ["one"]);
}

#[test]
fn newest_commit_stands_for_the_backlog() {
    let fixture = Fixture::with_steps(&["pass"]);
    poll(&fixture);
    for content in ["one", "two", "three"] {
        fixture.commit_file(content);
    }
    poll_with(&fixture, Backlog::TestNewest);
    poll(&fixture);
    assert_eq!(tested_sources(&fixture), ["three"]);
}

#[test]
fn commit_with_a_docker_problem_is_tested_again_after_a_restart() {
    let mut fixture = Fixture::with_steps(&["break and stop"]);
    poll(&fixture);
    fixture.commit_file("one");
    poll(&fixture);
    fixture.runner.stop = Default::default();
    fixture.config.steps[0].run = "pass".to_owned();
    poll(&fixture);
    assert_eq!(tested_sources(&fixture), ["one", "one"]);
}
