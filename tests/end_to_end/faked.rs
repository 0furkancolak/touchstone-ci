//! The whole program with a stand-in for the docker command.

use crate::project::{MIXED_LOG, MIXED_STEP, Project, wait_until};
use std::fs;
use std::process::Command;

const HANGING_STEP: &str = "echo $$ > ../../pid; sleep 300 & wait";

fn project(settings: &str, step: &str) -> Project {
    Project::fake(settings, step)
}

fn containers(project: &Project) -> usize {
    fs::read_dir(project.docker_dir().join("containers")).map_or(0, Iterator::count)
}

fn wait_for_step(project: &Project) -> String {
    let path = project.docker_dir().join("pid");
    let read = || fs::read_to_string(&path).unwrap_or_default();
    wait_until("the step runs", || read().ends_with('\n'));
    read().trim().to_owned()
}

fn assert_process_group_is_gone(leader: &str) {
    wait_until("the step's processes end", || {
        let processes = Command::new("ps").args(["-A", "-o", "pgid=,stat="]).output().unwrap().stdout;
        !String::from_utf8(processes).unwrap().lines().any(|line| {
            let mut fields = line.split_whitespace();
            fields.next() == Some(leader) && !fields.next().unwrap_or_default().starts_with('Z')
        })
    });
}

#[test]
fn passing_commit_is_logged_and_listed() {
    let project = project("", "test -f touchstone-ci.toml && echo first step");
    let output = project.run(&["run"]);
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let log = project.stdout(&["log"]);
    assert!(log.contains("\nfirst step\n") && log.contains("\nsecond step\n"), "{log}");
    assert!(project.newest_run().contains("passed"));
    assert_eq!(containers(&project), 0);
    assert_eq!(project.repository.git(&["status", "--porcelain"]), "");
}

#[test]
fn failed_step_ends_the_run() {
    let project = project("", "echo broken >&2; exit 3");
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let log = project.stdout(&["log", "main"]);
    assert!(log.contains("broken\n[touchstone-ci] first: failed"), "{log}");
    assert!(log.contains("exit code 3") && !log.contains("second step"), "{log}");
    assert_eq!(containers(&project), 0);
}

#[test]
fn log_keeps_the_order_of_both_streams() {
    let project = project("", MIXED_STEP);
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let log = project.stdout(&["log"]);
    assert!(log.contains(MIXED_LOG) && log.contains("exit code 9"), "{log}");
}

#[test]
fn running_step_is_visible() {
    let project = project("", HANGING_STEP);
    let mut running = project.spawn(&["run"]);
    wait_for_step(&project);
    assert!(project.spawned_stdout().ends_with("  first: running\n"), "{}", project.spawned_stdout());
    let run = project.newest_run();
    assert!(run.contains("running             -  "), "{run}");
    running.signal("INT");
    running.exit_code();
}

#[test]
fn timeout_leaves_nothing_behind() {
    let project = project("[limits]\nstep_seconds = 1", HANGING_STEP);
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    assert!(project.newest_run().contains("timed out"));
    assert_eq!(containers(&project), 0);
    assert_process_group_is_gone(&wait_for_step(&project));
}

#[test]
fn stop_signals_leave_nothing_behind() {
    for signal in ["INT", "TERM", "HUP", "QUIT"] {
        let project = project("", HANGING_STEP);
        let mut running = project.spawn(&["run"]);
        let step = wait_for_step(&project);
        assert_eq!(containers(&project), 1);
        running.signal(signal);
        assert_eq!(running.exit_code(), Some(130));
        assert!(project.newest_run().contains("interrupted"));
        assert_eq!(containers(&project), 0);
        assert_process_group_is_gone(&step);
    }
}

#[test]
fn next_start_cleans_up_after_a_killed_process() {
    let project = project("[limits]\nstep_seconds = 1", HANGING_STEP);
    let mut running = project.spawn(&["run"]);
    let step = wait_for_step(&project);
    running.signal("KILL");
    running.exit_code();
    assert_eq!(containers(&project), 1);
    assert!(project.newest_run().contains("running"));

    assert!(project.stdout(&["clean"]).contains("removed 1 container"));
    assert_eq!(containers(&project), 0);
    assert!(project.newest_run().contains("interrupted"));

    // A real container takes its processes with it, the fake one runs them on the host.
    Command::new("kill").args(["-s", "KILL", "--", &format!("-{step}")]).status().unwrap();
}

#[test]
fn watch_tests_new_commits_and_resumes() {
    let project = project("", "cat number");
    let mut watching = project.spawn(&["watch", "--interval", "1"]);
    let last_seen = project.repository.path().join(".git/touchstone-ci/last-seen.toml");
    wait_until("the branch position is saved", || last_seen.exists());

    project.repository.write("number", "one");
    project.repository.commit("one");
    wait_until("the commit is tested", || project.newest_run().contains("passed"));
    watching.signal("INT");
    assert_eq!(watching.exit_code(), Some(0));

    project.repository.write("number", "two");
    project.repository.commit("two");
    let _watching = project.spawn(&["watch", "--interval", "1"]);
    wait_until("the missed commit is tested", || {
        let list = project.stdout(&["list"]);
        list.matches("passed").count() == 2
    });
    assert!(project.stdout(&["log", "main"]).contains("two"));
    assert!(project.stdout(&["log", "main~1"]).contains("one"));
}

#[test]
fn watch_survives_unreadable_and_deleted_commits() {
    // The step of the commit "one" deletes the commit that waits behind it.
    let delete_next = "git update-ref refs/heads/main main~1 && git reflog expire --expire=now --all \
                       && git prune --expire=now";
    let step = format!("[ \"$(cat number)\" != one ] || (cd ../../../.. && {delete_next})");
    let project = project("", &step);
    let mut watching = project.spawn(&["watch", "--interval", "1"]);
    let last_seen = project.repository.path().join(".git/touchstone-ci/last-seen.toml");
    wait_until("the branch position is saved", || last_seen.exists());

    project.repository.write("number", "zero");
    project.repository.commit("zero");
    project.repository.commit_raw_subject(b"caf\xe9");
    wait_until("the unreadable subject is tested", || project.newest_run().contains("caf\u{fffd}"));

    // Both commits have to arrive together, so they are prepared on another branch.
    project.repository.git(&["checkout", "--quiet", "-b", "draft"]);
    project.repository.write("number", "one");
    project.repository.commit("one");
    let deleted = project.repository.commit("deleted");
    project.repository.git(&["checkout", "--quiet", "main"]);
    project.repository.git(&["branch", "--delete", "--force", "draft"]);
    project.repository.git(&["update-ref", "refs/heads/main", &deleted]);
    wait_until("the deleted commits are reported", || {
        let messages = project.spawned_stderr();
        messages.contains("was deleted before its test") && messages.contains("only the tip of `main`")
    });

    project.repository.write("number", "two");
    project.repository.commit("two");
    wait_until("the next commit is tested", || {
        project.newest_run().contains("passed") && project.newest_run().contains("two")
    });
    watching.signal("INT");
    assert_eq!(watching.exit_code(), Some(0));
}

#[test]
fn second_process_is_refused() {
    let project = project("", HANGING_STEP);
    let mut running = project.spawn(&["run"]);
    wait_for_step(&project);
    let second = project.run(&["run"]);
    assert_eq!(second.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&second.stderr).contains("another touchstone-ci"));
    assert_eq!(containers(&project), 1, "the first run keeps its container");
    running.signal("INT");
    running.exit_code();
}

#[test]
fn slow_removal_is_waited_for() {
    let project = project("", "true");
    fs::write(project.docker_dir().join("removes-slowly"), "").unwrap();
    let output = project.run(&["run"]);
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(containers(&project), 0);
}

#[test]
fn unusable_docker_is_reported() {
    let project = project("", "true");
    fs::write(project.docker_dir().join("broken"), "").unwrap();
    let output = project.run(&["run"]);
    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(message.contains("docker is not usable") && message.contains("cannot connect"), "{message}");
}

#[test]
fn bad_input_is_refused_before_docker_is_used() {
    let project = project("[limits]\ncpus = 0.0", "true");
    for arguments in [
        &["run"][..],
        &["watch"],
        &["log", "nothing"],
        &["watch", "--interval", "0"],
        &["list", "--limit", "0"],
    ] {
        assert_eq!(project.run(arguments).status.code(), Some(2), "{arguments:?}");
    }
    assert!(!project.docker_dir().join("calls").exists());
}
