//! Settings that reach the host: only the user of the machine can write them.

use crate::project::Project;
use std::fs;

#[test]
fn notify_command_gets_the_result() {
    let project = Project::fake("", "exit 3");
    project.write_local_settings(
        "[notify]\nrun = 'echo $TOUCHSTONE_CI_COMMIT $TOUCHSTONE_CI_RESULT $TOUCHSTONE_CI_SECONDS > notified'",
    );
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let commit = project.repository.git(&["rev-parse", "HEAD"]);
    let notified = fs::read_to_string(project.state_dir().join("notified")).unwrap();
    let runs: serde_json::Value = serde_json::from_str(&project.stdout(&["list", "--json"])).unwrap();
    let seconds = runs[0]["duration_ms"].as_u64().unwrap() / 1000;
    assert_eq!(notified, format!("{commit} failed {seconds}\n"));
}

#[test]
fn notify_spells_results_like_the_json_list() {
    let project = Project::fake("[limits]\nstep_seconds = 1", "sleep 300");
    project.write_local_settings("[notify]\nrun = 'echo $TOUCHSTONE_CI_RESULT > notified'");
    project.run(&["run"]);
    assert_eq!(fs::read_to_string(project.state_dir().join("notified")).unwrap(), "timed-out\n");
    assert!(project.stdout(&["list", "--json"]).contains("\"status\": \"timed-out\""));
}

#[test]
fn notify_problems_do_not_change_the_result() {
    for notify in ["run = 'exit 5'", "run = 'sleep 300'\ntimeout_seconds = 1"] {
        let project = Project::fake("", "true");
        project.write_local_settings(&format!("[notify]\n{notify}"));
        let output = project.run(&["run"]);
        assert_eq!(output.status.code(), Some(0), "{notify}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("notify"), "{notify}");
        assert!(project.newest_run().contains("passed"));
    }
}

#[test]
fn step_file_cannot_reach_the_host() {
    for setting in ["[notify]\nrun = 'touch hacked'", "[[cache]]\nsource = '/etc'\ntarget = '/cache'"] {
        let project = Project::fake(setting, "true");
        let output = project.run(&["run"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("local.toml"), "{setting}");
    }
}

#[test]
fn cache_is_mounted_read_only() {
    let project = Project::fake("", "true");
    let cache = project.repository.path().canonicalize().unwrap().join(".git/objects");
    project.write_local_settings(&format!("[[cache]]\nsource = '{}'\ntarget = '/cache'", cache.display()));
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    let calls = fs::read_to_string(project.docker_dir().join("calls")).unwrap();
    let mount = format!("--mount type=bind,source={},target=/cache,readonly", cache.display());
    assert!(calls.contains(&mount), "{calls}");
}
