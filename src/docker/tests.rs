use super::*;

fn arguments(config: &str) -> String {
    let config = Config::parse(&format!("{config}\n[[steps]]\nname = 'a'\nrun = 'b'")).unwrap();
    let command = create_command(&config, &[], &config.images[0], &["touchstone-ci.owner=/repo".to_owned()]);
    command.get_args().map(|argument| argument.to_str().unwrap()).collect::<Vec<_>>().join(" ")
}

#[test]
fn container_is_isolated_and_limited() {
    let arguments = arguments(
        "image = 'rust:1'\n[limits]\nmemory_mb = 64\ncpus = 0.5\nprocesses = 32\nstep_seconds = 10",
    );
    for expected in [
        "--label touchstone-ci.owner=/repo",
        "--network none",
        "--memory 64m --memory-swap 64m",
        "--cpus 0.5",
        "--pids-limit 32",
        "--cap-drop ALL",
        "--security-opt no-new-privileges",
    ] {
        assert!(arguments.contains(expected), "{expected} is not in {arguments}");
    }
    assert!(arguments.ends_with("--entrypoint sleep rust:1 310"), "{arguments}");
}

#[test]
fn network_can_be_opened() {
    assert!(arguments("image = 'a'\nnetwork = 'bridge'").contains("--network bridge"));
}

#[cfg(windows)]
#[test]
fn exit_status_becomes_a_step_ending() {
    use std::os::windows::process::ExitStatusExt;

    assert_eq!(step_ending(ExitStatus::from_raw(0)), StepEnding::Passed);
    assert_eq!(step_ending(ExitStatus::from_raw(3)), StepEnding::Failed { exit_code: 3 });
}

#[cfg(unix)]
#[test]
fn exit_status_becomes_a_step_ending() {
    use std::os::unix::process::ExitStatusExt;

    assert_eq!(step_ending(ExitStatus::from_raw(0)), StepEnding::Passed);
    assert_eq!(step_ending(ExitStatus::from_raw(3 << 8)), StepEnding::Failed { exit_code: 3 });
    assert_eq!(step_ending(ExitStatus::from_raw(9)), StepEnding::Failed { exit_code: 137 });
}
