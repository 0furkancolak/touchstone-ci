//! The live screen in a terminal that goes away. `script` provides the terminal, and it takes its
//! arguments in another order on Linux.

use crate::project::{Project, wait_until};
use std::fs;
use std::process::{Child, Command, Stdio};

/// Starts the live screen and writes its process id to `.git/watch-pid`.
fn watch_in_a_terminal(project: &Project) -> Child {
    let watch = project.command(&["watch", "--tui"]);
    let variables = watch.get_envs().filter_map(|(name, value)| Some((name, value?)));
    let mut terminal = Command::new("script");
    terminal.args(["-q", "/dev/null", "sh", "-c", "echo $$ > .git/watch-pid; exec \"$0\" \"$@\""]);
    terminal.arg(watch.get_program()).args(watch.get_args()).envs(variables);
    terminal.current_dir(project.repository.path());
    terminal.stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap()
}

/// A live screen that does not end keeps a processor busy for ever.
struct KilledAfterFailure<'a>(&'a str);

impl Drop for KilledAfterFailure<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = Command::new("kill").args(["-s", "KILL", self.0]).status();
        }
    }
}

fn is_alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

#[test]
fn closed_terminal_ends_the_live_screen() {
    let project = Project::fake("", "true");
    let mut terminal = watch_in_a_terminal(&project);
    wait_until("the live screen runs", || project.state_dir().join("last-seen.toml").exists());
    let pid = fs::read_to_string(project.repository.path().join(".git/watch-pid")).unwrap();
    let _cleanup = KilledAfterFailure(pid.trim());
    terminal.kill().unwrap();
    terminal.wait().unwrap();
    wait_until("touchstone-ci ends", || !is_alive(pid.trim()));
}
