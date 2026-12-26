//! Settings that reach the host: only the user of the machine can write them.

use crate::host::resolve;
use crate::project::Project;
use std::fs;

#[cfg(unix)]
const WRITE_ALL_VALUES: &str =
    "echo $TOUCHSTONE_CI_COMMIT $TOUCHSTONE_CI_RESULT $TOUCHSTONE_CI_SECONDS > notified";
#[cfg(unix)]
const WRITE_RESULT: &str = "echo $TOUCHSTONE_CI_RESULT > notified";
// Without the parentheses, cmd would take a digit in front of `>` as the number of a stream.
#[cfg(windows)]
const WRITE_ALL_VALUES: &str =
    "(echo %TOUCHSTONE_CI_COMMIT% %TOUCHSTONE_CI_RESULT% %TOUCHSTONE_CI_SECONDS%)> \"notified\"";
#[cfg(windows)]
const WRITE_RESULT: &str = "(echo %TOUCHSTONE_CI_RESULT%)> notified";

#[test]
fn notify_command_gets_the_result() {
    let project = Project::fake("", "exit 3");
    project.write_local_settings(&format!("[notify]\nrun = '{WRITE_ALL_VALUES}'"));
    assert_eq!(project.run(&["run"]).status.code(), Some(1));
    let commit = project.repository.git(&["rev-parse", "HEAD"]);
    let notified = fs::read_to_string(project.state_dir().join("notified")).unwrap();
    let runs: serde_json::Value = serde_json::from_str(&project.stdout(&["list", "--json"])).unwrap();
    let seconds = runs[0]["duration_ms"].as_u64().unwrap() / 1000;
    assert_eq!(notified.trim_end(), format!("{commit} failed {seconds}"));
}

#[test]
fn notify_spells_results_like_the_json_list() {
    let project = Project::fake("[limits]\nstep_seconds = 1", "sleep 300");
    project.write_local_settings(&format!("[notify]\nrun = '{WRITE_RESULT}'"));
    project.run(&["run"]);
    let notified = fs::read_to_string(project.state_dir().join("notified")).unwrap();
    assert_eq!(notified.trim_end(), "timed-out");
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
    let cache = resolve(project.repository.path()).join(".git").join("objects");
    project.write_local_settings(&format!("[[cache]]\nsource = '{}'\ntarget = '/cache'", cache.display()));
    assert_eq!(project.run(&["run"]).status.code(), Some(0));
    let calls = fs::read_to_string(project.docker_dir().join("calls")).unwrap();
    let mount = format!("--mount type=bind,source={},target=/cache,readonly", cache.display());
    assert!(calls.contains(&mount), "{calls}");
}
