use super::*;
use crate::testing::Fixture;

const QUICK: RetryPolicy = RetryPolicy { retries: 2, first_wait: Duration::from_millis(1) };

/// Returns the status and the number of attempts.
fn test_one_commit(script: &str, retry: RetryPolicy) -> (Status, usize) {
    let fixture = Fixture::with_steps(&[script]);
    let commit = fixture.commit_file("content");
    let record = Tester { pipeline: fixture.pipeline(), retry, notifier: None, keep: None }
        .test(&commit)
        .unwrap()
        .unwrap();
    (record.status, fixture.runner.scripts.borrow().len())
}

#[test]
fn docker_problems_are_retried_a_limited_number_of_times() {
    assert_eq!(test_one_commit("break", QUICK), (Status::Error, 3));
    assert_eq!(test_one_commit("break", RetryPolicy::NEVER), (Status::Error, 1));
}

#[test]
fn real_results_are_not_retried() {
    assert_eq!(test_one_commit("pass", QUICK), (Status::Passed, 1));
    assert_eq!(test_one_commit("fail", QUICK), (Status::Failed, 1));
    assert_eq!(test_one_commit("hang", QUICK), (Status::TimedOut, 1));
    assert_eq!(test_one_commit("stop", QUICK), (Status::Interrupted, 1));
}

#[test]
fn stop_ends_the_wait() {
    let endless = RetryPolicy { retries: 2, first_wait: Duration::from_secs(3600) };
    assert_eq!(test_one_commit("break and stop", endless), (Status::Interrupted, 1));

    let fixture = Fixture::with_steps(&["break"]);
    let commit = fixture.commit_file("content");
    let (store, stop) = (&fixture.store, &fixture.runner.stop);
    let is_saved = || store.run(&commit).is_ok_and(|run| run.is_some_and(|run| run.status == Status::Error));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !is_saved() {
                std::thread::sleep(Duration::from_millis(10));
            }
            stop.raise();
        });
        let tester = Tester { pipeline: fixture.pipeline(), retry: endless, notifier: None, keep: None };
        assert_eq!(tester.test(&commit).unwrap().unwrap().status, Status::Error);
    });
}

#[test]
fn old_results_are_deleted_after_a_run() {
    let fixture = Fixture::with_steps(&["pass"]);
    let tester =
        Tester { pipeline: fixture.pipeline(), retry: RetryPolicy::NEVER, notifier: None, keep: Some(2) };
    for content in ["one", "two", "three"] {
        tester.test(&fixture.commit_file(content)).unwrap();
        std::thread::sleep(Duration::from_millis(3));
    }
    let left: Vec<_> = fixture.store.runs().unwrap().into_iter().map(|run| run.unwrap().subject).collect();
    assert_eq!(left, ["three", "two"]);
}
