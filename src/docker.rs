//! Runs containers through the `docker` command.

use crate::config::{Config, Network};
use crate::container::{ContainerId, ContainerRunner, Job, StepEnding};
use crate::local::Cache;
use crate::process::{self, Ending, Guard, Supervision};
use crate::stop::StopFlag;
use crate::upload;
use anyhow::{Context, Result, bail, ensure};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

/// `docker exec` carries stdout and stderr separately and loses their order, so they are joined
/// inside the container. The step's script stays a parameter of its own and needs no quoting.
const JOIN_STREAMS: &str = r#"exec sh -c "$1" 2>&1"#;
const OWNER_LABEL: &str = "touchstone-ci.owner";
const JOB_LABEL: &str = "touchstone-ci.job";
const DISK_CHECK_INTERVAL: Duration = Duration::from_secs(1);
pub const WORKSPACE: &str = "/workspace";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
/// A busy Mac needed more than a minute.
const CREATE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Added to the sum of all step limits, for copying and for docker's own delays.
const LIFETIME_MARGIN_SECONDS: u64 = 5 * 60;
/// A container that docker is already removing stays in the list until its files are gone. With
/// OrbStack that took more than half a minute.
const REMOVE_TIMEOUT: Duration = Duration::from_secs(2 * 60);
const REMOVE_RETRY_DELAY: Duration = Duration::from_millis(200);

pub struct Docker<'a> {
    owner: String,
    stop: &'a StopFlag,
}

impl<'a> Docker<'a> {
    /// `owner` tells the containers of one repository apart from those of another.
    pub fn new(owner: String, stop: &'a StopFlag) -> Self {
        Self { owner, stop }
    }

    pub fn with_config(self, config: &'a Config, caches: &'a [Cache]) -> DockerRunner<'a> {
        DockerRunner { docker: self, config, caches }
    }

    /// Removes the containers of all jobs of the repository and returns how many there were.
    pub fn remove_containers(&self) -> Result<usize> {
        self.remove_labelled(&[self.owner_label()])
    }

    /// Ignores the stop flag, because it also has to work after Ctrl-C.
    fn remove_labelled(&self, labels: &[String]) -> Result<usize> {
        let found = self.list_containers(labels)?;
        let mut remaining = found.clone();
        let started = Instant::now();
        while !remaining.is_empty() {
            let is_in_time = started.elapsed() < REMOVE_TIMEOUT;
            ensure!(is_in_time, "docker did not remove these containers: {}", remaining.join(" "));
            // A container that is already being removed makes this fail, so only the list counts.
            let _ = run_to_end(remove_command(&remaining));
            remaining = self.list_containers(labels)?;
            if !remaining.is_empty() {
                thread::sleep(REMOVE_RETRY_DELAY);
            }
        }
        Ok(found.len())
    }

    /// Containers that carry all of the labels.
    fn list_containers(&self, labels: &[String]) -> Result<Vec<String>> {
        let mut command = docker(["ps", "--all", "--quiet", "--no-trunc"]);
        for label in labels {
            command.args(["--filter", &format!("label={label}")]);
        }
        Ok(run_to_end(command)?.lines().map(str::to_owned).collect())
    }

    fn owner_label(&self) -> String {
        format!("{OWNER_LABEL}={}", self.owner)
    }

    /// Jobs run side by side, so each one removes only its own container.
    fn job_labels(&self, job: &Job) -> [String; 2] {
        [self.owner_label(), format!("{JOB_LABEL}={}", job.name)]
    }
}

pub struct DockerRunner<'a> {
    docker: Docker<'a>,
    config: &'a Config,
    caches: &'a [Cache],
}

impl ContainerRunner for DockerRunner<'_> {
    fn start(&self, job: &Job, source: &Path, log: &mut (dyn Write + Send)) -> Result<ContainerId> {
        self.fetch_missing_image(job.image, log)?;
        let container = self.create(job)?;
        self.copy_source(source, &container)?;
        run_to_end(docker(["start", &container.0]))?;
        Ok(container)
    }

    fn run_step(
        &self,
        container: &ContainerId,
        script: &str,
        log: &mut (dyn Write + Send),
    ) -> Result<StepEnding> {
        let command = docker(["exec", &container.0, "sh", "-c", JOIN_STREAMS, "sh", script]);
        let supervision = Supervision { timeout: self.config.limits.step_timeout(), stop: self.docker.stop };
        let disk_limit = self.config.limits.disk_bytes();
        let is_full =
            || disk_limit.is_some_and(|limit| written_bytes(container).is_some_and(|size| size > limit));
        let guard = disk_limit.map(|_| Guard { interval: DISK_CHECK_INTERVAL, is_violated: &is_full });
        let ending = process::run_guarded(command, &supervision, guard, log);
        let ending = match ending.context("cannot run `docker exec`")? {
            Ending::Exited(status) => step_ending(status),
            Ending::TimedOut => StepEnding::TimedOut,
            Ending::Stopped => StepEnding::Interrupted,
            Ending::GuardViolated => StepEnding::DiskFull,
        };
        if let StepEnding::Failed { .. } = ending {
            ensure_running(container)?;
        }
        Ok(ending)
    }

    fn copy_out(&self, container: &ContainerId, path: &str, archive: &mut (dyn Write + Send)) -> Result<()> {
        let command = docker(["cp", &format!("{}:{WORKSPACE}/{path}", container.0), "-"]);
        process::run_to_writer(command, &self.transfer(), archive)
    }

    fn remove_containers(&self, job: &Job) -> Result<()> {
        self.docker.remove_labelled(&self.docker.job_labels(job)).map(drop)
    }
}

impl DockerRunner<'_> {
    fn fetch_missing_image(&self, image: &str, log: &mut (dyn Write + Send)) -> Result<()> {
        if run_to_end(docker(["image", "inspect", "--format", "{{.Id}}", image])).is_ok() {
            return Ok(());
        }
        match process::run_logged(docker(["pull", image]), &self.transfer(), log)? {
            Ending::Exited(status) if status.success() => Ok(()),
            Ending::Exited(_) => bail!("cannot pull the image `{image}`, the log has the reason"),
            Ending::TimedOut => bail!("pulling the image `{image}` took too long"),
            Ending::Stopped | Ending::GuardViolated => bail!("pulling the image was interrupted"),
        }
    }

    /// Not interruptible and with a long limit: a container created after its command was killed
    /// would be missed by cleanup.
    fn create(&self, job: &Job) -> Result<ContainerId> {
        let labels = self.docker.job_labels(job);
        let command = create_command(self.config, self.caches, job.image, &labels);
        let id = run_for(CREATE_TIMEOUT, command)?;
        ensure!(!id.trim().is_empty(), "docker did not return a container id");
        Ok(ContainerId(id.trim().to_owned()))
    }

    /// Copies instead of mounting, so that nothing in the container can write to the host's files.
    fn copy_source(&self, source: &Path, container: &ContainerId) -> Result<()> {
        let command = docker(["cp", "--quiet", "-", &format!("{}:/", container.0)]);
        let name = Path::new(WORKSPACE.trim_start_matches('/'));
        process::run_with_input(command, &self.transfer(), |input| {
            upload::pack(source, name, &mut BufWriter::new(input))
        })
    }

    fn transfer(&self) -> Supervision<'_> {
        Supervision { timeout: TRANSFER_TIMEOUT, stop: self.docker.stop }
    }
}

fn create_command(config: &Config, caches: &[Cache], image: &str, labels: &[String]) -> Command {
    let limits = &config.limits;
    let memory = format!("{}m", limits.memory_mb);
    let network = match config.network {
        Network::None => "none",
        Network::Bridge => "bridge",
    };
    let mut command = docker(["create", "--rm", "--init", "--pull", "never", "--log-driver", "none"]);
    for label in labels {
        command.args(["--label", label]);
    }
    command.args(["--network", network]);
    // Equal values mean no swap on top of the memory limit.
    command.args(["--memory", &memory, "--memory-swap", &memory]);
    command.args(["--cpus", &limits.cpus.to_string()]);
    command.args(["--pids-limit", &limits.processes.to_string()]);
    command.args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]);
    // The copied files belong to root, and without capabilities only root can then write to them.
    command.args(["--user", "0:0", "--workdir", WORKSPACE, "--env", "CI=true"]);
    for cache in caches {
        let (source, target) = (cache.source.display(), cache.target.display());
        command.arg("--mount").arg(format!("type=bind,source={source},target={target},readonly"));
    }
    // The container only waits for `docker exec`. Its end is limited, so that it goes away
    // by itself even if touchstone-ci is killed and never started again.
    command.args(["--entrypoint", "sleep", image, &lifetime_seconds(config).to_string()]);
    command
}

fn lifetime_seconds(config: &Config) -> u64 {
    config.limits.step_seconds * config.steps.len() as u64 + LIFETIME_MARGIN_SECONDS
}

/// What the container wrote on top of its image. Asked for instead of `--storage-opt size`, which
/// docker silently ignores with its default storage. `None` if docker does not answer: a lost
/// container is noticed elsewhere.
fn written_bytes(container: &ContainerId) -> Option<u64> {
    let format = "{{.SizeRw}}";
    let size =
        run_to_end(docker(["container", "inspect", "--size", "--format", format, &container.0])).ok()?;
    size.trim().parse().ok()
}

/// `docker exec` reports a lost container or daemon with an exit code that looks like a failed step.
fn ensure_running(container: &ContainerId) -> Result<()> {
    let state = run_to_end(docker(["container", "inspect", "--format", "{{.State.Running}}", &container.0]))
        .context("the container was lost during the step")?;
    ensure!(state.trim() == "true", "the container ended during the step");
    Ok(())
}

fn remove_command(containers: &[String]) -> Command {
    let mut command = docker(["rm", "--force", "--volumes"]);
    command.args(containers);
    command
}

fn step_ending(status: ExitStatus) -> StepEnding {
    if status.success() {
        return StepEnding::Passed;
    }
    StepEnding::Failed { exit_code: exit_code(status) }
}

#[cfg(unix)]
fn exit_code(status: ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;

    const SIGNAL_EXIT_BASE: i32 = 128;
    let killed_by = status.signal().unwrap_or_default();
    status.code().unwrap_or(SIGNAL_EXIT_BASE + killed_by)
}

/// Windows has no signals, so there always is a code.
#[cfg(windows)]
fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_default()
}

fn docker<const N: usize>(arguments: [&str; N]) -> Command {
    let mut command = Command::new("docker");
    command.args(arguments);
    command
}

fn run_to_end(command: Command) -> Result<String> {
    run_for(COMMAND_TIMEOUT, command)
}

fn run_for(timeout: Duration, command: Command) -> Result<String> {
    let supervision = Supervision { timeout, stop: &StopFlag::never() };
    let output = process::run_captured(command, &supervision)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

#[cfg(test)]
mod tests;
