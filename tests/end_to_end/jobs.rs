//! Several containers at once, several images, artifacts and automatic pruning.

use crate::project::{Engine, Project, wait_until};
use std::fs;

/// Each step waits until the other one runs too, which only works side by side.
const MEET: &str = "touch ../../met-$$; n=0
while [ $(ls ../.. | grep -c met-) -lt 2 ]; do n=$((n+1)); [ $n -lt 100 ] || exit 1; sleep 0.05; done";

fn project_with_images(step: &str) -> Project {
    let project = Project::new(Engine::Fake, "images = ['one', 'two']", step);
    assert_eq!(project.run(&["check"]).status.code(), Some(0));
    project
}

#[test]
fn images_run_side_by_side_with_two_jobs() {
    let project = project_with_images(MEET);
    let output = project.run(&["run", "--jobs", "2"]);
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("\n  one: passed in") && output.contains("\n  two: passed in"), "{output}");
    let log = project.stdout(&["log"]);
    assert!(log.contains("== one ==\n") && log.contains("== two ==\n"), "{log}");
}

#[test]
fn one_job_is_the_default() {
    // A second container next to the own one would show up in the listing.
    let project = project_with_images("sleep 0.2; test $(ls .. | wc -l) = 1");
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    project.write_local_settings("jobs = 2");
    assert_eq!(project.run(&["run"]).status.code(), Some(1), "the local setting changes the default");
}

#[test]
fn branches_do_not_wait_for_each_other() {
    let project = Project::fake("", MEET);
    project.repository.git(&["branch", "release"]);
    let _watching = project.spawn_watch("release", &["--branch=main", "--branch=release", "--jobs=2"]);
    wait_until("both positions are known", || {
        fs::read_to_string(project.state_dir().join("last-seen.toml")).unwrap().lines().count() == 2
    });
    project.repository.commit("on main");
    let tree = project.repository.git(&["rev-parse", "main^{tree}"]);
    let other = project.repository.git(&["commit-tree", &tree, "-p", "release", "-m", "on release"]);
    project.repository.git(&["update-ref", "refs/heads/release", &other]);
    wait_until("both commits pass", || project.stdout(&["list"]).matches("  passed  ").count() == 2);
}

#[test]
fn ctrl_c_removes_all_containers() {
    let project = project_with_images("echo ready; sleep 300");
    let mut running = project.spawn(&["run", "--jobs", "2"]);
    wait_until("both steps run", || project.stdout(&["log"]).matches("ready").count() == 2);
    running.signal("INT");
    assert_eq!(running.exit_code(), Some(130));
    assert_eq!(fs::read_dir(project.docker_dir().join("containers")).unwrap().count(), 0);
}

#[test]
fn artifacts_are_copied_and_links_are_not() {
    let step = "mkdir -p out/deep; echo result > out/deep/a.txt; ln -s /etc/passwd out/link";
    let project = Project::fake("", step);
    let settings = fs::read_to_string(project.repository.path().join("touchstone-ci.toml")).unwrap();
    let with_artifacts =
        settings.replacen("[[steps]]\nname = 'first'", "[[steps]]\nartifacts = ['out']\nname = 'first'", 1);
    project.repository.write("touchstone-ci.toml", &with_artifacts);
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    let status = project.stdout(&["status"]);
    let directory = status.lines().find_map(|line| line.strip_prefix("artifacts: ")).unwrap();
    assert_eq!(fs::read_to_string(format!("{directory}/out/deep/a.txt")).unwrap(), "result\n");
    assert!(fs::symlink_metadata(format!("{directory}/out/link")).is_err());
}

#[test]
fn keep_setting_prunes_after_every_run() {
    let project = Project::fake("", "true");
    project.write_local_settings("keep = 1");
    for subject in ["one", "two"] {
        project.repository.commit(subject);
        assert_eq!(project.run(&["run"]).status.code(), Some(0));
    }
    let list = project.stdout(&["list"]);
    assert!(list.contains("two") && !list.contains("one"), "{list}");
}
