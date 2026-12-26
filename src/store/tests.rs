use super::*;
use crate::testing::{Fixture, commit_id};
use std::io::Write;

fn begin(fixture: &Fixture, id: char) -> RunRecord {
    let commit = commit_id(&id.to_string().repeat(40));
    fixture.store.begin_run(&commit, "subject".to_owned()).unwrap()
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
    std::mem::forget(fixture.store.create_work_dir(&abandoned).unwrap());

    // The fixture holds the real lock, any other one shows the same.
    let lock = StoreLock { _file: File::open(if cfg!(windows) { "NUL" } else { "/dev/null" }).unwrap() };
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
    let mut log = RunLog::create(&path, 4, StepOutput::LogOnly).unwrap();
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

/// Writes the pieces of output to a log with room for 8 bytes, followed by a note.
fn log_with_note(output: &[&str]) -> String {
    let fixture = Fixture::with_steps(&["pass"]);
    let path = fixture.store.root().join("log.txt");
    let mut log = RunLog::create(&path, 8, StepOutput::LogOnly).unwrap();
    for piece in output {
        log.write_all(piece.as_bytes()).unwrap();
    }
    log.note("end").unwrap();
    fs::read_to_string(path).unwrap()
}

#[test]
fn notes_start_on_their_own_line() {
    assert_eq!(log_with_note(&["1/3\n", "3/3"]), "1/3\n3/3\n[touchstone-ci] end\n");
}

#[test]
fn notes_add_no_empty_lines() {
    assert_eq!(log_with_note(&[]), "[touchstone-ci] end\n");
    assert_eq!(log_with_note(&["3/3", "\n"]), "3/3\n[touchstone-ci] end\n");
}

#[test]
fn full_log_ends_its_last_line_once() {
    let limit_note = "[touchstone-ci] log limit reached, the rest of the output is not kept\n";
    for (output, kept) in [("1234567\nmore", "1234567\n"), ("12345678more", "12345678\n")] {
        assert_eq!(log_with_note(&[output]), format!("{kept}{limit_note}[touchstone-ci] end\n"));
    }
    assert_eq!(log_with_note(&["12345678"]), "12345678\n[touchstone-ci] end\n");
}

#[test]
fn prune_counts_only_finished_runs() {
    let fixture = Fixture::with_steps(&["pass"]);
    let running = begin(&fixture, 'a').commit;
    let newest = finish(&fixture, 'b', Status::Failed, 300);
    let old = finish(&fixture, 'c', Status::Passed, 200);
    let damaged = finish(&fixture, 'd', Status::Passed, 400);
    fs::write(fixture.store.result_path(&damaged), "status = ").unwrap();

    let pruned = fixture.store.prune(1, PruneMode::Delete).unwrap();
    let pruned: Vec<_> = pruned.into_iter().map(|run| run.commit).collect();
    assert_eq!(pruned, [old, damaged]);
    let left: Vec<_> = readable_runs(&fixture).into_iter().map(|run| run.commit).collect();
    assert_eq!(left, [running, newest]);
}

#[test]
fn history_keeps_every_test_of_a_commit() {
    let fixture = Fixture::with_steps(&["pass"]);
    for status in [Status::Failed, Status::Passed, Status::Interrupted] {
        let record = RunRecord { status, ..begin(&fixture, 'a') };
        fixture.store.finish_run(&record).unwrap();
    }
    let path = fixture.store.root().join("history.jsonl");
    let mut file = File::options().append(true).open(path).unwrap();
    file.write_all(b"{\"commit\": cut short").unwrap();
    assert_eq!(fixture.store.history().unwrap().len(), 2, "interrupted tests say nothing");
}
