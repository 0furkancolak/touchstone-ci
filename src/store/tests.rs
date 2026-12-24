use super::*;
use crate::testing::{Fixture, commit_id};
use std::io::Write;

const LOG_BYTES: u64 = 1024;

fn begin(fixture: &Fixture, id: char) -> RunRecord {
    let commit = commit_id(&id.to_string().repeat(40));
    fixture.store.begin_run(&commit, "subject".to_owned(), LOG_BYTES).unwrap().0
}

fn finish(fixture: &Fixture, id: char, status: Status, started_at_unix_ms: u64) -> CommitId {
    let record = RunRecord { status, started_at_unix_ms, ..begin(fixture, id) };
    fixture.store.save(&record).unwrap();
    record.commit
}

fn readable_runs(fixture: &Fixture) -> Vec<RunRecord> {
    fixture.store.runs().unwrap().into_iter().flatten().collect()
}

#[test]
fn runs_are_listed_newest_first() {
    let fixture = Fixture::with_steps(&["pass"]);
    let older = finish(&fixture, 'a', Status::Passed, 100);
    let newer = finish(&fixture, 'b', Status::Failed, 200);
    let commits: Vec<_> = readable_runs(&fixture).into_iter().map(|run| run.commit).collect();
    assert_eq!(commits, [newer, older]);
}

#[test]
fn runs_of_the_same_second_keep_their_order() {
    let fixture = Fixture::with_steps(&["pass"]);
    let mut started = Vec::new();
    for id in ['b', 'c', 'a'] {
        started.insert(0, begin(&fixture, id).commit);
        std::thread::sleep(Duration::from_millis(3));
    }
    let listed: Vec<_> = readable_runs(&fixture).into_iter().map(|run| run.commit).collect();
    assert_eq!(listed, started);
}

#[test]
fn damaged_result_does_not_hide_others() {
    let fixture = Fixture::with_steps(&["pass"]);
    let good = finish(&fixture, 'a', Status::Passed, 100);
    let damaged = finish(&fixture, 'b', Status::Passed, 200);
    fs::write(fixture.store.result_path(&damaged), "status = ").unwrap();
    fs::write(fixture.store.runs_dir().join(".DS_Store"), "").unwrap();

    assert_eq!(fixture.store.runs().unwrap().len(), 2);
    assert_eq!(readable_runs(&fixture)[0].commit, good);
    assert!(!fixture.store.has_final_result(&damaged));
}

#[test]
fn recover_marks_abandoned_runs_and_removes_files() {
    let fixture = Fixture::with_steps(&["pass"]);
    let abandoned = begin(&fixture, 'a').commit;
    std::mem::forget(fixture.store.create_work_dir().unwrap());

    // The fixture holds the real lock, any other one shows the same.
    let lock = StoreLock { _file: File::open("/dev/null").unwrap() };
    fixture.store.recover(&lock).unwrap();

    assert_eq!(readable_runs(&fixture)[0].status, Status::Interrupted);
    assert!(!fixture.store.has_final_result(&abandoned));
    assert!(!fixture.store.work_dir().exists());
}

#[test]
fn only_one_process_gets_the_lock() {
    let fixture = Fixture::with_steps(&["pass"]);
    assert!(fixture.store.lock().is_err_and(|error| error.to_string().contains("another touchstone-ci")));
}

#[test]
fn last_seen_is_kept_per_branch() {
    let store = &Fixture::with_steps(&["pass"]).store;
    let (first, second) = (commit_id(&"a".repeat(40)), commit_id(&"b".repeat(40)));
    fs::create_dir_all(store.root()).unwrap();
    assert_eq!(store.last_seen("main").unwrap(), None);
    store.set_last_seen("main", &first).unwrap();
    store.set_last_seen("feature/x.y", &second).unwrap();
    assert_eq!(store.last_seen("main").unwrap(), Some(first));
    assert_eq!(store.last_seen("feature/x.y").unwrap(), Some(second));
}

#[test]
fn finds_runs_by_unique_prefix() {
    let fixture = Fixture::with_steps(&["pass"]);
    let commit = finish(&fixture, 'a', Status::Passed, 1);
    assert_eq!(fixture.store.find_run("aaaa").unwrap(), Some(commit));
    assert_eq!(fixture.store.find_run("a").unwrap(), None, "too short");
    assert_eq!(fixture.store.find_run("bbbb").unwrap(), None);
}

#[test]
fn log_drops_output_beyond_the_limit() {
    let fixture = Fixture::with_steps(&["pass"]);
    let path = fixture.store.root().join("log.txt");
    let mut log = RunLog::create(&path, 4).unwrap();
    log.write_all(b"123").unwrap();
    log.write_all(b"456").unwrap();
    log.write_all(b"789").unwrap();
    log.note("end").unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(
        text,
        "1234\n[touchstone-ci] log limit reached, the rest of the output is not kept\n[touchstone-ci] end\n"
    );
}
