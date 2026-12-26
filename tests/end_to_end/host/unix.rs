use crate::project::wait_until;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// Everything that asks the program to end.
pub const END_SIGNALS: [&str; 4] = ["INT", "TERM", "HUP", "QUIT"];

/// Writes the number of its process group to the file `pid` and starts a second process.
pub const HANGING_STEP: &str = "echo $$ > ../../pid; sleep 300 & wait";

pub fn install_fake_docker(script: &str, directory: &Path) {
    symlink(script, directory.join("docker")).unwrap();
}

/// The program that finds the fake docker of `directory` in its `PATH`.
pub fn program_beside_fake_docker(_directory: &Path) -> PathBuf {
    env!("CARGO_BIN_EXE_touchstone-ci").into()
}

pub fn prepare_for_signals(_program: &mut Command) {}

pub fn send_signal(program: &Child, name: &str) {
    let sent = Command::new("kill").args(["-s", name, &program.id().to_string()]).status().unwrap();
    assert!(sent.success());
}

pub fn assert_step_is_gone(group: &str) {
    wait_until("the step's processes end", || {
        let processes = Command::new("ps").args(["-A", "-o", "pgid=,stat="]).output().unwrap().stdout;
        !String::from_utf8(processes).unwrap().lines().any(|line| {
            let mut fields = line.split_whitespace();
            fields.next() == Some(group) && !fields.next().unwrap_or_default().starts_with('Z')
        })
    });
}

/// A real container takes its processes with it, the fake one runs them on the host.
pub fn end_step_of_killed_program(group: &str) {
    Command::new("kill").args(["-s", "KILL", "--", &format!("-{group}")]).status().unwrap();
}

/// Without links.
pub fn resolve(path: &Path) -> PathBuf {
    path.canonicalize().unwrap()
}
