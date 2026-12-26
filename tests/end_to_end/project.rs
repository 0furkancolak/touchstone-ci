//! A repository with a step file, and the touchstone-ci program to run on it.

use crate::host;
use crate::repository::TestRepository;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Child, Command, Output};
use std::thread;
use std::time::{Duration, Instant};

/// Only a failing test waits this long. Starting a container took 24 seconds on a busy Mac.
const PATIENCE: Duration = Duration::from_secs(3 * 60);

/// Mixes both streams, quotes, several lines and a parameter, and ends with its own exit code.
pub const MIXED_STEP: &str = "echo 1; echo 2 >&2; echo \"3 'x'\"
echo \"4 $0\" >&2
echo 5; exit 9";
pub const MIXED_LOG: &str =
    "[touchstone-ci] step: first\n1\n2\n3 'x'\n4 sh\n5\n[touchstone-ci] first: failed";

const FAKE_DOCKER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/end_to_end/fake_docker.sh");

pub enum Engine {
    Fake,
    Real,
}

pub struct Project {
    pub repository: TestRepository,
    engine: Engine,
}

impl Project {
    /// `step` is the script of a step that is followed by one more, which prints `second step`.
    pub fn new(engine: Engine, settings: &str, step: &str) -> Self {
        let repository = TestRepository::new();
        repository.write(
            "touchstone-ci.toml",
            &format!(
                "{settings}\n[[steps]]\nname = 'first'\nrun = '''{step}'''\n\
                 [[steps]]\nname = 'second'\nrun = 'echo second step'\n"
            ),
        );
        repository.commit("add steps");
        let project = Self { repository, engine };
        fs::create_dir_all(project.docker_dir().join("bin")).unwrap();
        host::install_fake_docker(FAKE_DOCKER, &project.docker_dir().join("bin"));
        project
    }

    /// With the fake docker.
    pub fn fake(settings: &str, step: &str) -> Self {
        Self::new(Engine::Fake, &format!("image = 'fake'\n{settings}"), step)
    }

    pub fn state_dir(&self) -> PathBuf {
        self.repository.path().join(".git/touchstone-ci")
    }

    /// Writes the settings that belong to the user of this machine.
    pub fn write_local_settings(&self, content: &str) {
        fs::create_dir_all(self.state_dir()).unwrap();
        fs::write(self.state_dir().join("local.toml"), content).unwrap();
    }

    /// Starts `watch` and returns once it knows the position of `branch`.
    pub fn spawn_watch(&self, branch: &str, arguments: &[&str]) -> Background {
        let watching = self.spawn(&[&["watch", "--interval", "1"], arguments].concat());
        let last_seen = self.state_dir().join("last-seen.toml");
        wait_until("the branch position is saved", || {
            fs::read_to_string(&last_seen).is_ok_and(|positions| positions.contains(branch))
        });
        watching
    }

    /// Where the fake docker keeps its containers.
    pub fn docker_dir(&self) -> PathBuf {
        self.repository.path().join(".git/fake-docker")
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let program = match self.engine {
            Engine::Fake => host::program_beside_fake_docker(&self.docker_dir().join("bin")),
            Engine::Real => env!("CARGO_BIN_EXE_touchstone-ci").into(),
        };
        let mut command = Command::new(program);
        command.current_dir(self.repository.path()).args(arguments);
        if let Engine::Fake = self.engine {
            let path = std::env::var_os("PATH").unwrap();
            let directories = [self.docker_dir().join("bin")].into_iter().chain(std::env::split_paths(&path));
            command.env("PATH", std::env::join_paths(directories).unwrap());
            // The script cuts paths into pieces at `/`.
            let docker_dir = self.docker_dir().to_str().unwrap().replace(std::path::MAIN_SEPARATOR, "/");
            command.env("FAKE_DOCKER_DIR", docker_dir);
            command.env("FAKE_DOCKER_SCRIPT", FAKE_DOCKER);
        }
        command
    }

    pub fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    pub fn stdout(&self, arguments: &[&str]) -> String {
        String::from_utf8(self.run(arguments).stdout).unwrap()
    }

    pub fn spawn(&self, arguments: &[&str]) -> Background {
        let stdout = File::create(self.stdout_path()).unwrap();
        let stderr = File::create(self.stderr_path()).unwrap();
        let mut command = self.command(arguments);
        host::prepare_for_signals(&mut command);
        Background(command.stdout(stdout).stderr(stderr).spawn().unwrap())
    }

    /// What the last spawned program wrote to stdout so far.
    pub fn spawned_stdout(&self) -> String {
        fs::read_to_string(self.stdout_path()).unwrap()
    }

    /// What the last spawned program wrote to stderr so far.
    pub fn spawned_stderr(&self) -> String {
        fs::read_to_string(self.stderr_path()).unwrap()
    }

    fn stdout_path(&self) -> PathBuf {
        self.repository.path().join(".git/spawned-stdout")
    }

    fn stderr_path(&self) -> PathBuf {
        self.repository.path().join(".git/spawned-stderr")
    }

    /// The result of the newest run, as `list` shows it.
    pub fn newest_run(&self) -> String {
        self.stdout(&["list"]).lines().nth(1).unwrap_or_default().to_owned()
    }
}

/// A failing test shows the log, which has the reason of an error.
impl Drop for Project {
    fn drop(&mut self) {
        if thread::panicking()
            && let Ok(output) = self.command(&["log"]).output()
        {
            eprintln!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

/// A touchstone-ci that is killed if a test fails before it ends.
pub struct Background(Child);

impl Background {
    pub fn signal(&self, name: &str) {
        host::send_signal(&self.0, name);
    }

    pub fn exit_code(&mut self) -> Option<i32> {
        wait_until("touchstone-ci ends", || self.0.try_wait().unwrap().is_some());
        self.0.wait().unwrap().code()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn wait_until(what: &str, condition: impl FnMut() -> bool) {
    let mut condition = condition;
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < PATIENCE, "waited too long until {what}");
        thread::sleep(Duration::from_millis(20));
    }
}
