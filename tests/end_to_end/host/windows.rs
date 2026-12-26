use crate::project::wait_until;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::OnceLock;
use windows_sys::Win32::System::Console::{AllocConsole, CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

/// The only event that can be sent to a single program. The others reach the same handler.
pub const END_SIGNALS: [&str; 1] = ["BREAK"];

/// Writes the numbers of the shell and of a second process to the file `pid`. The shell of Git
/// counts in its own way. The number that Windows uses is only final once `sleep` has replaced the
/// copy of the shell that starts it.
pub const HANGING_STEP: &str = "sleep 300 &
until grep -q sleep /proc/$!/cmdline; do sleep 0.1; done
echo $(cat /proc/$$/winpid) $(cat /proc/$!/winpid) > ../../pid; wait";

pub fn install_fake_docker(_script: &str, directory: &Path) {
    std::fs::copy(fake_docker_program(), directory.join("docker.exe")).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_touchstone-ci"), program_beside_fake_docker(directory)).unwrap();
}

/// Windows looks beside the program first, then in its own directory and only then in `PATH`. A real
/// docker may be in the directory of Windows, as on the machines of GitHub.
pub fn program_beside_fake_docker(directory: &Path) -> PathBuf {
    directory.join("touchstone-ci.exe")
}

/// Compiled once for all tests of this process.
fn fake_docker_program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/end_to_end/fake_docker_windows.rs");
        let name = format!("fake-docker-{}.exe", std::process::id());
        let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let compiler = std::env::var_os("RUSTC").unwrap_or("rustc".into());
        let compiled = Command::new(compiler)
            .args(["--edition", "2024", "--crate-name", "fake_docker", source, "-o"])
            .arg(&program)
            .status()
            .unwrap();
        assert!(compiled.success());
        program
    })
}

pub fn prepare_for_signals(program: &mut Command) {
    // Ctrl+Break travels through a console. This fails if there is one already, which is fine.
    // SAFETY: the call takes nothing.
    unsafe { AllocConsole() };
    program.creation_flags(CREATE_NEW_PROCESS_GROUP);
}

pub fn send_signal(program: &Child, name: &str) {
    if name == "KILL" {
        let program = program.id().to_string();
        assert!(Command::new("taskkill").args(["/f", "/pid", &program]).status().unwrap().success());
        return;
    }
    // SAFETY: the call takes plain integers and the handle of the child is still open.
    let result = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, program.id()) };
    assert_ne!(result, 0, "{}", std::io::Error::last_os_error());
}

pub fn assert_step_is_gone(processes: &str) {
    let processes: Vec<_> = processes.split_whitespace().collect();
    assert_eq!(processes.len(), 2, "{processes:?}");
    wait_until("the step's processes end", || !processes.iter().any(|process| is_running(process)));
}

fn is_running(process: &str) -> bool {
    let filter = format!("PID eq {process}");
    let output = Command::new("tasklist").args(["/nh", "/fo", "csv", "/fi", &filter]).output().unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{process}\""))
}

/// Windows ends them together with the killed program.
pub fn end_step_of_killed_program(processes: &str) {
    assert_step_is_gone(processes);
}

/// Without links, and without the prefix that only a few programs understand.
pub fn resolve(path: &Path) -> PathBuf {
    let resolved = path.canonicalize().unwrap();
    resolved.to_str().unwrap().trim_start_matches(r"\\?\").into()
}
