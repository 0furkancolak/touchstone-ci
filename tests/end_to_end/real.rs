//! The whole program with real docker. Needs a running daemon and a local image that has `sh`:
//!
//! ```text
//! docker pull alpine:3.20
//! cargo test -- --ignored
//! ```

use crate::project::{Engine, MIXED_LOG, MIXED_STEP, Project, wait_until};
use std::process::Command;

const SETTINGS: &str = "image = 'alpine:3.20'\n[limits]\nmemory_mb = 64\nprocesses = 32\nstep_seconds = 3";

/// Longer than the test takes with a slow docker, because the container has to outlive it.
const OTHER_CONTAINER_SECONDS: &str = "1800";

fn project(step: &str) -> Project {
    Project::new(Engine::Real, SETTINGS, step)
}

fn docker(arguments: &[&str]) -> String {
    let output = Command::new("docker").args(arguments).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn containers(project: &Project) -> usize {
    let state = project.repository.path().canonicalize().unwrap().join(".git/touchstone-ci");
    let filter = format!("label=touchstone-ci.owner={}", state.display());
    docker(&["ps", "--all", "--quiet", "--filter", &filter]).lines().count()
}

fn wait_for_step(project: &Project) {
    wait_until("the step runs", || project.stdout(&["log"]).contains("ready"));
}

#[test]
#[ignore = "needs docker"]
fn container_has_no_network_and_no_privileges() {
    let project = project("ls /sys/class/net; grep CapEff /proc/self/status; touch /workspace/new");
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    let log = project.stdout(&["log"]);
    assert!(log.contains("step: first\nlo\nCapEff:\t0000000000000000\n"), "{log}");
    assert_eq!(containers(&project), 0);
    assert_eq!(project.repository.git(&["status", "--porcelain"]), "");
}

/// Root without capabilities can only do this with its own files.
#[test]
#[ignore = "needs docker"]
fn steps_can_change_the_tested_files() {
    let project = project(
        "set -e; ls -ldn sub sub/*; echo more >> sub/file; touch sub/new; chmod 700 sub/file; rm sub/file",
    );
    std::fs::create_dir(project.repository.path().join("sub")).unwrap();
    project.repository.write("sub/file", "content");
    project.repository.commit("files in a directory");
    assert_eq!(project.run(&["run"]).status.code(), Some(0), "{}", project.stdout(&["log"]));
}

#[test]
#[ignore = "needs docker"]
fn log_keeps_the_order_of_both_streams() {
    let project = project(MIXED_STEP);
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let log = project.stdout(&["log"]);
    assert!(log.contains(MIXED_LOG) && log.contains("exit code 9"), "{log}");
}

#[test]
#[ignore = "needs docker"]
fn memory_limit_ends_the_step() {
    let settings = SETTINGS.replace("step_seconds = 3", "step_seconds = 30");
    let step = "x=$(head -c 200000000 /dev/zero | tr '\\0' a); echo survived";
    let project = Project::new(Engine::Real, &settings, step);
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let log = project.stdout(&["log"]);
    assert!(log.contains("exit code 137") && !log.contains("survived"), "{log}");
    assert_eq!(containers(&project), 0);
}

#[test]
#[ignore = "needs docker"]
fn process_limit_stops_a_fork_bomb() {
    let project = project("bomb() { bomb | bomb & }; bomb; sleep 60");
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    assert_eq!(containers(&project), 0);
}

#[test]
#[ignore = "needs docker"]
fn timeout_and_ctrl_c_remove_only_our_container() {
    let other = docker(&[
        "run",
        "--detach",
        "--rm",
        "--label",
        "touchstone-ci.owner=/other",
        "alpine:3.20",
        "sleep",
        OTHER_CONTAINER_SECONDS,
    ]);
    let project = project("echo ready; sleep 60");
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    assert!(project.newest_run().contains("timed out"));
    assert_eq!(containers(&project), 0);

    project.repository.commit("again");
    let mut running = project.spawn(&["run"]);
    wait_for_step(&project);
    running.signal("INT");
    assert_eq!(running.exit_code(), Some(130));
    assert_eq!(containers(&project), 0);

    assert_eq!(docker(&["ps", "--quiet", "--no-trunc", "--filter", &format!("id={other}")]), other);
    docker(&["rm", "--force", &other]);
}

#[test]
#[ignore = "needs docker"]
fn container_of_a_killed_process_is_removed_later() {
    let project = project("echo ready; sleep 60");
    let mut running = project.spawn(&["run"]);
    wait_for_step(&project);
    running.signal("KILL");
    running.exit_code();
    assert_eq!(containers(&project), 1);
    assert!(project.stdout(&["clean"]).contains("removed 1 container"));
    assert_eq!(containers(&project), 0);
}

#[test]
#[ignore = "needs docker"]
fn cache_can_be_read_but_not_written() {
    let project =
        project("cat /cache/data; echo changed > /cache/data; test ! -e /cache/new && ! touch /cache/new");
    let cache = project.repository.path().canonicalize().unwrap().join(".git/cache");
    std::fs::create_dir(&cache).unwrap();
    std::fs::write(cache.join("data"), "cached\n").unwrap();
    project.write_local_settings(&format!("[[cache]]\nsource = '{}'\ntarget = '/cache'", cache.display()));
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    let log = project.stdout(&["log"]);
    assert!(log.contains("\ncached\n") && log.contains("Read-only file system"), "{log}");
    assert_eq!(std::fs::read_to_string(cache.join("data")).unwrap(), "cached\n");
}

#[test]
#[ignore = "needs docker"]
fn network_exists_only_when_asked_for() {
    let project = Project::new(Engine::Real, &format!("network = 'bridge'\n{SETTINGS}"), "ls /sys/class/net");
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    assert!(project.stdout(&["log"]).contains("\neth0\n"));
}

#[test]
#[ignore = "needs docker"]
fn container_that_ends_during_a_step_is_an_error() {
    let project = project("kill -TERM 1; sleep 2; exit 1");
    assert_eq!(project.run(&["run"]).status.code(), Some(2));
    assert!(project.newest_run().contains("error"));
    assert_eq!(containers(&project), 0);
}

#[test]
#[ignore = "needs docker"]
fn disk_limit_ends_the_step() {
    let settings = format!("{SETTINGS}\ndisk_mb = 20").replace("step_seconds = 3", "step_seconds = 30");
    let step = "head -c 60000000 /dev/zero > /big; sleep 25";
    let project = Project::new(Engine::Real, &settings, step);
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let log = project.stdout(&["log"]);
    assert!(log.contains("limits.disk_mb") && !log.contains("timed out"), "{log}");
    assert_eq!(containers(&project), 0);
}

#[test]
#[ignore = "needs docker"]
fn artifacts_come_out_of_the_container() {
    let step = "mkdir -p out/deep; echo result > out/deep/a.txt; ln -s /etc/passwd out/link'''\n\
                artifacts = ['out/deep', 'missing', 'out/link']\n#'''";
    let project = project(step);
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    let kept = project
        .state_dir()
        .join("runs")
        .join(project.repository.git(&["rev-parse", "HEAD"]))
        .join("artifacts");
    assert_eq!(std::fs::read_to_string(kept.join("out/deep/a.txt")).unwrap(), "result\n");
    assert!(std::fs::symlink_metadata(kept.join("out/link")).is_err());
    assert!(project.stdout(&["log"]).contains("artifact missing was not kept"));
}

#[test]
#[ignore = "needs docker"]
fn parallel_jobs_remove_only_their_own_container() {
    const SLOW_IMAGE: &str = "touchstone-ci-test-slow";
    let settings =
        SETTINGS.replace("image = 'alpine:3.20'", &format!("images = ['alpine:3.20', '{SLOW_IMAGE}']"));
    // The first job ends early. Its cleanup must not end the second one.
    let project = Project::new(Engine::Real, &settings, "sleep ${SECONDS_TO_SLEEP:-0}; echo survived");
    let template = docker(&["create", "alpine:3.20"]);
    docker(&["commit", "--change", "ENV SECONDS_TO_SLEEP=2", template.trim(), SLOW_IMAGE]);
    docker(&["rm", template.trim()]);

    let output = project.run(&["run", "--jobs", "2"]);
    docker(&["rmi", SLOW_IMAGE]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(project.stdout(&["log"]).matches("\nsurvived\n").count(), 2);
    assert_eq!(containers(&project), 0);
}
