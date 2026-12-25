//! Several branches, `--latest-only` and retries.

use crate::project::{Project, wait_until};
use std::fs;

/// Puts one commit per subject on `branch` in a single move, and leaves `main` checked out.
fn push_together(project: &Project, branch: &str, subjects: &[&str]) {
    project.repository.git(&["checkout", "--quiet", "-b", "draft", branch]);
    for subject in subjects {
        project.repository.commit(subject);
    }
    project.repository.git(&["update-ref", &format!("refs/heads/{branch}"), "draft"]);
    project.repository.git(&["checkout", "--quiet", "--force", "main"]);
    project.repository.git(&["branch", "--delete", "--force", "draft"]);
}

fn list_contains(project: &Project, subject: &str) -> bool {
    project.stdout(&["list"]).lines().any(|row| row.contains(subject) && row.contains("passed"))
}

#[test]
fn several_branches_are_watched() {
    let project = Project::fake("", "true");
    project.repository.git(&["branch", "release"]);
    let _watching = project.spawn_watch("release", &["--branch", "main", "--branch", "release"]);
    push_together(&project, "release", &["on release"]);
    push_together(&project, "main", &["on main"]);
    wait_until("both branches are tested", || {
        list_contains(&project, "on release") && list_contains(&project, "on main")
    });
}

#[test]
fn latest_only_skips_commits_that_piled_up() {
    let project = Project::fake("", "true");
    let _watching = project.spawn_watch("main", &["--latest-only"]);
    push_together(&project, "main", &["older", "newest"]);
    wait_until("the newest commit is tested", || list_contains(&project, "newest"));
    assert!(!project.stdout(&["list"]).contains("older"));
    assert!(project.spawned_stdout().contains("2 new commits, testing only the newest"));
}

#[test]
fn docker_problem_is_retried() {
    let project = Project::fake("", "true");
    let _watching = project.spawn_watch("main", &["--retry-wait", "1"]);
    fs::write(project.docker_dir().join("refuse-once"), "").unwrap();
    project.repository.commit("unlucky");
    wait_until("the second attempt passes", || list_contains(&project, "unlucky"));
    let output = project.spawned_stdout();
    assert!(output.contains("daemon is restarting") && output.contains("retry 1 of 3 in 1s"), "{output}");
}

#[test]
fn retries_can_be_turned_off() {
    let project = Project::fake("", "true");
    let _watching = project.spawn_watch("main", &["--retries", "0"]);
    fs::write(project.docker_dir().join("refuse-once"), "").unwrap();
    project.repository.commit("unlucky");
    wait_until("the attempt fails", || project.newest_run().contains("error"));
    project.repository.commit("next");
    wait_until("the next commit is tested", || list_contains(&project, "next"));
    assert!(!list_contains(&project, "unlucky"));
}

#[test]
fn container_that_vanishes_is_not_a_failed_test() {
    let project = Project::fake("", "rm -r \"$PWD\"; exit 1");
    assert_eq!(project.run(&["run"]).status.code(), Some(2));
    assert!(project.newest_run().contains("error"));
}

#[test]
fn live_screen_needs_a_terminal() {
    let output = Project::fake("", "true").run(&["watch", "--tui"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("needs a terminal"));
}
