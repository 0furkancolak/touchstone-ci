use super::*;
use crate::store::StepRecord;
use crate::testing::commit_id;

fn entry(commit: char, status: Status, duration_ms: u64) -> HistoryEntry {
    let step = StepRecord { name: "test".to_owned(), image: None, status, exit_code: None, duration_ms };
    HistoryEntry { commit: commit_id(&commit.to_string().repeat(40)), steps: vec![step] }
}

#[test]
fn flaky_means_both_results_on_one_commit() {
    let history = [
        entry('a', Status::Passed, 100),
        entry('b', Status::Failed, 100),
        entry('b', Status::Passed, 100),
        entry('c', Status::Failed, 100),
        entry('c', Status::TimedOut, 100),
        entry('c', Status::Skipped, 0),
    ];
    let stats = collect(&history);
    assert_eq!((stats[0].runs, stats[0].passed), (5, 2));
    assert_eq!(stats[0].flaky_commits, [commit_id(&"b".repeat(40))]);
}

#[test]
fn trend_compares_newest_runs_with_older_ones() {
    let runs = |durations: &[u64]| {
        let history: Vec<_> =
            durations.iter().map(|duration| entry('a', Status::Passed, *duration)).collect();
        collect(&history)[0].trend_percent
    };
    assert_eq!(runs(&[100, 100, 100, 150, 150, 150]), Some(50));
    assert_eq!(runs(&[200, 200, 200, 100, 100, 100]), Some(-50));
    assert_eq!(runs(&[100, 100, 100, 150]), None, "too few runs");
    assert_eq!(runs(&[0, 0, 0, 1, 1, 1]), None);
}

#[test]
fn table_is_readable() {
    let table = table(&collect(&[entry('a', Status::Passed, 1_500), entry('a', Status::Failed, 10)]));
    let expected = "STEP   RUNS  PASSED    MEDIAN   TREND\n\
                    test      2     50%      1.5s       -\n\
                    \nflaky, both passed and failed on the same commit:\n  test: aaaaaaaaaa\n";
    assert_eq!(table, expected);
    assert_eq!(super::table(&[]), "no finished runs yet\n");
}
