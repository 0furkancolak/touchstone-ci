//! `status`, `list --json`, `prune` and `run --follow`.

use crate::project::{Project, wait_until};
use std::fs;

/// Runs one commit per number; the step fails on the number 0.
fn project_with_runs(numbers: &[&str]) -> (Project, Vec<String>) {
    let project = Project::fake("", "test $(cat number) != 0");
    let commits = numbers.iter().map(|number| {
        project.repository.write("number", number);
        let commit = project.repository.commit(&format!("number {number}"));
        project.run(&["run"]);
        commit
    });
    let commits = commits.collect();
    (project, commits)
}

fn has_record(project: &Project, commit: &str) -> bool {
    project.state_dir().join("runs").join(commit).exists()
}

#[test]
fn status_tells_the_result_by_exit_code() {
    let (project, commits) = project_with_runs(&["1", "0"]);
    let exit_code = |commit: &str| project.run(&["status", commit]).status.code();
    assert_eq!(exit_code(&commits[0]), Some(0));
    assert_eq!(exit_code("HEAD"), Some(1));
    assert_eq!(exit_code("main~2"), Some(3), "never tested");
    assert_eq!(exit_code("nothing"), Some(2));
    assert!(project.stdout(&["status", "HEAD"]).contains("failed"));
}

#[test]
fn status_of_a_docker_problem_is_an_error() {
    let project = Project::fake("", "true");
    fs::write(project.docker_dir().join("refuse-once"), "").unwrap();
    project.run(&["run"]);
    assert_eq!(project.run(&["status"]).status.code(), Some(2));
}

#[test]
fn list_is_available_as_json() {
    let (project, commits) = project_with_runs(&["1", "0"]);
    let list: serde_json::Value = serde_json::from_str(&project.stdout(&["list", "--json"])).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(list[0]["commit"], commits[1].as_str());
    assert_eq!(list[0]["status"], "failed");
    assert_eq!(list[0]["steps"][0]["exit_code"], 1);
    assert_eq!(list[1]["subject"], "number 1");
}

#[test]
fn json_list_without_runs_is_empty() {
    assert_eq!(Project::fake("", "true").stdout(&["list", "--json"]), "[]\n");
}

#[test]
fn prune_keeps_the_newest_runs() {
    let (project, commits) = project_with_runs(&["1", "2", "3"]);
    let neighbour = project.state_dir().join("runs/notes.txt");
    fs::write(&neighbour, "not a run").unwrap();

    let preview = project.stdout(&["prune", "--keep", "1", "--dry-run"]);
    assert!(preview.contains("number 1") && preview.contains("number 2"), "{preview}");
    assert!(!preview.contains("number 3"), "{preview}");
    assert!(commits.iter().all(|commit| has_record(&project, commit)), "a dry run removes nothing");

    assert_eq!(project.run(&["prune", "--keep", "1"]).status.code(), Some(0));
    let kept: Vec<_> = commits.iter().map(|commit| has_record(&project, commit)).collect();
    assert_eq!(kept, [false, false, true]);
    assert!(neighbour.exists());
}

#[test]
fn prune_does_not_touch_a_run_in_progress() {
    let project = Project::fake("", "echo ready; sleep 300");
    let mut running = project.spawn(&["run"]);
    wait_until("the step runs", || project.stdout(&["log"]).contains("ready"));
    assert_eq!(project.run(&["prune", "--keep", "0"]).status.code(), Some(0));
    assert!(project.stdout(&["log"]).contains("ready"));
    running.signal("INT");
    assert_eq!(running.exit_code(), Some(130));
}

#[test]
fn follow_shows_the_output_while_the_step_runs() {
    let project = Project::fake("", "printf 'live\\033[2J\\n'; sleep 300");
    let mut running = project.spawn(&["run", "--follow"]);
    wait_until("the output appears", || project.spawned_stdout().contains("live\u{fffd}[2J\n"));
    running.signal("INT");
    running.exit_code();

    let unfinished_line = Project::fake("", "printf 3/3");
    let output = unfinished_line.stdout(&["run", "--follow"]);
    assert!(output.contains("  first: running\n3/3\n  first: passed"), "{output}");
    assert!(!unfinished_line.stdout(&["run"]).contains("3/3"));
}

#[test]
fn report_is_one_html_file() {
    let (project, commits) = project_with_runs(&["1", "0"]);
    let path = project.state_dir().join("report.html");
    let path_text = path.to_str().unwrap();
    assert_eq!(project.run(&["report", "--output", path_text]).status.code(), Some(0));
    let page = fs::read_to_string(&path).unwrap();
    assert!(commits.iter().all(|commit| page.contains(&commit[..10])));
    assert!(page.contains("class=\"failed\"") && page.contains("[touchstone-ci] step: first"));

    fs::write(&path, "something else").unwrap();
    assert_eq!(project.run(&["report", "--output", path_text]).status.code(), Some(2));
    assert_eq!(fs::read_to_string(&path).unwrap(), "something else");
}
