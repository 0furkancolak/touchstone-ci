use super::*;
use std::io::Read;

const LONG: Duration = Duration::from_secs(30);
const SHORT: Duration = Duration::from_millis(200);

fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

fn is_alive(pid: &str) -> bool {
    let state = Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap().stdout;
    let state = String::from_utf8(state).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

fn wait_until_dead(pid: &str) {
    let started = Instant::now();
    while is_alive(pid) {
        assert!(started.elapsed() < Duration::from_secs(5), "process {pid} is still alive");
        thread::sleep(POLL_INTERVAL);
    }
}

#[test]
fn log_keeps_the_order_of_stdout_and_stderr() {
    let mut log = Vec::new();
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    let ending = run_logged(shell("echo 1; echo 2 >&2; echo 3; exit 4"), &supervision, &mut log).unwrap();
    assert!(matches!(ending, Ending::Exited(status) if status.code() == Some(4)));
    assert_eq!(log, b"1\n2\n3\n");
}

#[test]
fn timeout_kills_the_child_and_its_children() {
    let supervision = Supervision { timeout: SHORT, stop: &StopFlag::never() };
    let mut log = Vec::new();
    let ending = run_logged(shell("sleep 300 & echo $!; wait"), &supervision, &mut log).unwrap();
    assert_eq!(ending, Ending::TimedOut);
    wait_until_dead(String::from_utf8(log).unwrap().trim());
}

#[test]
fn stop_flag_ends_a_running_child() {
    let stop = StopFlag::default();
    let from_elsewhere = stop.clone();
    thread::spawn(move || {
        thread::sleep(SHORT);
        from_elsewhere.raise();
    });
    let started = Instant::now();
    let ending = run_logged(shell("sleep 300"), &Supervision { timeout: LONG, stop: &stop }, &mut Vec::new());
    assert_eq!(ending.unwrap(), Ending::Stopped);
    assert!(started.elapsed() < LONG);
}

#[test]
fn captured_failure_carries_stderr() {
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    let error = run_captured(shell("echo reason >&2; exit 1"), &supervision).unwrap_err();
    assert!(error.to_string().contains("reason"));
}

#[test]
fn input_reaches_the_command_and_errors_of_both_sides_are_kept() {
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    let send = |script, bytes: &'static [u8]| {
        run_with_input(shell(script), &supervision, move |mut input| Ok(input.write_all(bytes)?))
    };
    send("test $(cat) = hello", b"hello").unwrap();
    // More than a pipe holds, so writing would never end if the command's end went unnoticed.
    let error = send("echo reason >&2; exit 1", &[0; 1 << 20]).unwrap_err();
    assert!(error.to_string().contains("reason"));

    let error = run_with_input(shell("cat > /dev/null"), &supervision, |_| bail!("unreadable")).unwrap_err();
    assert!(format!("{error:#}").contains("unreadable"));
}

#[test]
fn captured_output_is_bounded() {
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    let error = run_captured(shell("exec cat /dev/zero"), &supervision).unwrap_err();
    assert!(format!("{error:#}").contains("too large"));
}

#[test]
fn missing_program_is_an_error() {
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    let error = run_captured(Command::new("touchstone-ci-no-such-program"), &supervision).unwrap_err();
    assert!(error.to_string().contains("touchstone-ci-no-such-program"));
}

#[test]
fn guard_ends_a_running_child_and_judges_a_finished_one() {
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    for script in ["sleep 300", "true"] {
        let guard = Guard { interval: SHORT, is_violated: &|| true };
        let ending = run_guarded(shell(script), &supervision, Some(guard), &mut Vec::new()).unwrap();
        assert_eq!(ending, Ending::GuardViolated, "{script}");
    }
}

#[test]
fn pipe_does_not_leak_into_a_child_of_another_thread() {
    const CHILDREN: usize = 100;
    let started = Instant::now();
    thread::scope(|scope| {
        let start_child = |_| spawn(Command::new("sleep").arg("30")).unwrap();
        let spawning = scope.spawn(move || (0..CHILDREN).map(start_child).collect::<Vec<_>>());
        while !spawning.is_finished() {
            let (mut reader, writer) = pipe().unwrap();
            drop(writer);
            // Waits for the end of every child that got the write end.
            assert_eq!(reader.read(&mut [0]).unwrap(), 0);
        }
        for mut child in spawning.join().unwrap() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    });
    assert!(started.elapsed() < LONG, "a child kept a pipe of another thread open");
}
