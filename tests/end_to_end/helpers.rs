//! `init`, `check`, `rerun`, `stats` and `log --color`.

use crate::project::Project;
use crate::repository::TestRepository;
use std::fs;
use std::process::{Command, Output};

fn run_in(repository: &TestRepository, arguments: &[&str]) -> Output {
    let program = env!("CARGO_BIN_EXE_touchstone-ci");
    Command::new(program).current_dir(repository.path()).args(arguments).output().unwrap()
}

#[test]
fn init_writes_a_valid_file_and_never_replaces_one() {
    let repository = TestRepository::new();
    repository.write("Cargo.toml", "[package]");
    assert_eq!(run_in(&repository, &["init"]).status.code(), Some(0));
    let path = repository.path().join("touchstone-ci.toml");
    assert!(fs::read_to_string(&path).unwrap().contains("cargo test"));
    assert_eq!(run_in(&repository, &["check"]).status.code(), Some(0));

    fs::write(&path, "mine").unwrap();
    let second = run_in(&repository, &["init"]);
    assert_eq!(second.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&second.stderr).contains("already exists"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
}

#[test]
fn check_finds_mistakes_in_both_files() {
    let project = Project::fake("", "true");
    let summary = project.stdout(&["check"]);
    assert!(summary.contains("steps: first, second") && summary.contains("network: none"), "{summary}");
    project.write_local_settings("jobs = 0");
    assert_eq!(project.run(&["check"]).status.code(), Some(2));
    assert_eq!(Project::fake("nonsense = 1", "true").run(&["check"]).status.code(), Some(2));
    assert!(!project.docker_dir().join("calls").exists(), "docker is not needed");
}

/// Fails until the file `fixed` exists next to the fake docker's containers.
const FIXABLE: &str = "test -e ../../fixed || test $(cat number) != 0";

#[test]
fn rerun_repeats_only_what_did_not_pass() {
    let project = Project::fake("", FIXABLE);
    for number in ["1", "0"] {
        project.repository.write("number", number);
        project.repository.commit(&format!("number {number}"));
        project.run(&["run"]);
    }
    assert_eq!(project.run(&["rerun"]).status.code(), Some(1));
    fs::write(project.docker_dir().join("fixed"), "").unwrap();
    let output = project.run(&["rerun"]);
    assert_eq!(output.status.code(), Some(0));
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("number 0") && !output.contains("number 1"), "{output}");
    assert!(project.stdout(&["rerun"]).contains("nothing to run again"));
}

#[test]
fn stats_show_flaky_steps() {
    let project = Project::fake("", FIXABLE);
    project.repository.write("number", "0");
    let commit = project.repository.commit("sometimes");
    project.run(&["run"]);
    fs::write(project.docker_dir().join("fixed"), "").unwrap();
    project.run(&["run"]);
    let stats = project.stdout(&["stats"]);
    let row = stats.lines().find(|line| line.starts_with("first")).unwrap();
    let columns: Vec<_> = row.split_whitespace().collect();
    assert_eq!(columns[1..4], ["(fake)", "2", "50%"], "{stats}");
    assert!(stats.contains(&format!("first (fake): {}", &commit[..10])), "{stats}");
}

#[test]
fn colors_are_shown_on_request() {
    let project = Project::fake("", "printf '\\033[31mred\\033[0m \\033[2Jcleared\\n'");
    project.run(&["run"]);
    assert!(!project.stdout(&["log"]).contains('\u{1b}'));
    let colored = project.stdout(&["log", "--color"]);
    assert!(colored.contains("\u{1b}[31mred\u{1b}[0m \u{fffd}[2Jcleared"), "{colored}");
}
