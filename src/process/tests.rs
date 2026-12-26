use super::*;
use std::io::Read;

const LONG: Duration = Duration::from_secs(30);
const SHORT: Duration = Duration::from_millis(200);
#[cfg(unix)]
const ENOUGH_TO_START: Duration = SHORT;
#[cfg(windows)]
const ENOUGH_TO_START: Duration = Duration::from_secs(5);

fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

/// Prints the number that the system gives to the child in the background.
#[cfg(unix)]
const PRINT_CHILD: &str = "echo $!";
/// The shell of Git counts in its own way. The number that Windows uses is only final once `sleep`
/// has replaced the copy of the shell that starts it.
#[cfg(windows)]
const PRINT_CHILD: &str = "until grep -q sleep /proc/$!/cmdline; do sleep 0.1; done; cat /proc/$!/winpid";

#[cfg(windows)]
fn is_alive(pid: &str) -> bool {
    let filter = format!("PID eq {pid}");
    let output = Command::new("tasklist").args(["/nh", "/fo", "csv", "/fi", &filter]).output().unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

#[cfg(unix)]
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

#[cfg(windows)]
#[test]
fn abandoned_child_leaves_nothing_behind() {
    let mut command = shell(&format!("sleep 300 & {PRINT_CHILD}; wait"));
    command.stdout(Stdio::piped());
    let (mut child, group) = spawn(&mut command, Console::Own).unwrap();
    let mut output = io::BufReader::new(child.stdout.take().unwrap());
    let mut background = String::new();
    io::BufRead::read_line(&mut output, &mut background).unwrap();
    assert!(is_alive(background.trim()));

    abandon(&mut child, group);
    wait_until_dead(background.trim());
    // The end of the output is what the readers wait for.
    output.read_to_string(&mut background).unwrap();
}

#[test]
fn timeout_kills_the_child_and_its_children() {
    let supervision = Supervision { timeout: ENOUGH_TO_START, stop: &StopFlag::never() };
    let mut log = Vec::new();
    let script = format!("sleep 300 & {PRINT_CHILD}; wait");
    let ending = run_logged(shell(&script), &supervision, &mut log).unwrap();
    assert_eq!(ending, Ending::TimedOut);
    let child = String::from_utf8(log).unwrap();
    assert!(child.trim().parse::<u32>().is_ok(), "{child:?}");
    wait_until_dead(child.trim());
}

#[test]
fn what_an_ended_command_left_running_goes_on() {
    let supervision = Supervision { timeout: LONG, stop: &StopFlag::never() };
    let file = std::env::temp_dir().join(format!("touchstone-ci-left-running-{}", std::process::id()));
    let path = file.to_str().unwrap().replace('\\', "/");
    let script = format!("(sleep 1; echo done > '{path}') > /dev/null 2>&1 &");
    let ending = run_logged(shell(&script), &supervision, &mut Vec::new()).unwrap();
    assert!(matches!(ending, Ending::Exited(status) if status.success()));
    assert!(!file.exists());
    let started = Instant::now();
    while !file.exists() {
        assert!(started.elapsed() < LONG, "the second process was ended");
        thread::sleep(POLL_INTERVAL);
    }
    std::fs::remove_file(file).unwrap();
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
        let start_child = |_| spawn(Command::new("sleep").arg("30"), Console::Own).unwrap();
        let spawning = scope.spawn(move || (0..CHILDREN).map(start_child).collect::<Vec<_>>());
        while !spawning.is_finished() {
            let (mut reader, writer) = pipe().unwrap();
            drop(writer);
            // Waits for the end of every child that got the write end.
            assert_eq!(reader.read(&mut [0]).unwrap(), 0);
        }
        for (mut child, _group) in spawning.join().unwrap() {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    });
    assert!(started.elapsed() < LONG, "a child kept a pipe of another thread open");
}
