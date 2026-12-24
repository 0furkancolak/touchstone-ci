//! Runs containers through the `docker` command.

use crate::config::{Config, Network};
use crate::container::{ContainerId, ContainerRunner, StepEnding};
use crate::local::Cache;
use crate::process::{self, Ending, Supervision};
use crate::stop::StopFlag;
use anyhow::{Context, Result, bail, ensure};
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::thread;
use std::time::Duration;

/// `docker exec` carries stdout and stderr separately and loses their order, so they are joined
/// inside the container. The step's script stays a parameter of its own and needs no quoting.
const JOIN_STREAMS: &str = r#"exec sh -c "$1" 2>&1"#;
const OWNER_LABEL: &str = "touchstone-ci.owner";
pub const WORKSPACE: &str = "/workspace";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Added to the sum of all step limits, for copying and for docker's own delays.
const LIFETIME_MARGIN_SECONDS: u64 = 5 * 60;
const REMOVE_ATTEMPTS: usize = 10;
const REMOVE_RETRY_DELAY: Duration = Duration::from_millis(200);
const SIGNAL_EXIT_BASE: i32 = 128;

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

    /// See [`ContainerRunner::remove_containers`]. Ignores the stop flag, because it also
    /// has to work after Ctrl-C.
    pub fn remove_containers(&self) -> Result<usize> {
        let found = self.list_containers()?;
        let mut remaining = found.clone();
        for _ in 0..REMOVE_ATTEMPTS {
            if remaining.is_empty() {
                return Ok(found.len());
            }
            // A container that is already being removed makes this fail, so only the list counts.
            let _ = run_to_end(remove_command(&remaining));
            remaining = self.list_containers()?;
            if !remaining.is_empty() {
                thread::sleep(REMOVE_RETRY_DELAY);
            }
        }
        ensure!(remaining.is_empty(), "docker did not remove these containers: {}", remaining.join(" "));
        Ok(found.len())
    }

    fn list_containers(&self) -> Result<Vec<String>> {
        let mut command = docker(["ps", "--all", "--quiet", "--no-trunc", "--filter"]);
        command.arg(format!("label={}", self.owner_label()));
        Ok(run_to_end(command)?.lines().map(str::to_owned).collect())
    }

    fn owner_label(&self) -> String {
        format!("{OWNER_LABEL}={}", self.owner)
    }
}

pub struct DockerRunner<'a> {
    docker: Docker<'a>,
    config: &'a Config,
    caches: &'a [Cache],
}

impl ContainerRunner for DockerRunner<'_> {
    fn start(&self, source: &Path, log: &mut (dyn Write + Send)) -> Result<ContainerId> {
        self.fetch_missing_image(log)?;
        let container = self.create()?;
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
        let ending =
            match process::run_logged(command, &supervision, log).context("cannot run `docker exec`")? {
                Ending::Exited(status) => step_ending(status),
                Ending::TimedOut => StepEnding::TimedOut,
                Ending::Stopped => StepEnding::Interrupted,
            };
        if let StepEnding::Failed { .. } = ending {
            ensure_running(container)?;
        }
        Ok(ending)
    }

    fn remove_containers(&self) -> Result<usize> {
        self.docker.remove_containers()
    }
}

impl DockerRunner<'_> {
    fn fetch_missing_image(&self, log: &mut (dyn Write + Send)) -> Result<()> {
        let image = self.config.image.as_str();
        if run_to_end(docker(["image", "inspect", "--format", "{{.Id}}", image])).is_ok() {
            return Ok(());
        }
        match process::run_logged(docker(["pull", image]), &self.transfer(), log)? {
            Ending::Exited(status) if status.success() => Ok(()),
            Ending::Exited(_) => bail!("cannot pull the image `{image}`, the log has the reason"),
            Ending::TimedOut => bail!("pulling the image `{image}` took too long"),
            Ending::Stopped => bail!("pulling the image was interrupted"),
        }
    }

    /// Not interruptible: a container created after its command was killed would be missed by cleanup.
    fn create(&self) -> Result<ContainerId> {
        let id = run_to_end(create_command(self.config, self.caches, &self.docker.owner_label()))?;
        ensure!(!id.trim().is_empty(), "docker did not return a container id");
        Ok(ContainerId(id.trim().to_owned()))
    }

    /// Copies instead of mounting, so that nothing in the container can write to the host's files.
    fn copy_source(&self, source: &Path, container: &ContainerId) -> Result<()> {
        let mut command = docker(["cp", "--quiet"]);
        command.arg(source.join(".")).arg(format!("{}:{WORKSPACE}", container.0));
        process::run_captured(command, &self.transfer()).map(drop)
    }

    fn transfer(&self) -> Supervision<'_> {
        Supervision { timeout: TRANSFER_TIMEOUT, stop: self.docker.stop }
    }
}

fn create_command(config: &Config, caches: &[Cache], owner_label: &str) -> Command {
    let limits = &config.limits;
    let memory = format!("{}m", limits.memory_mb);
    let network = match config.network {
        Network::None => "none",
        Network::Bridge => "bridge",
    };
    let mut command = docker(["create", "--rm", "--init", "--pull", "never", "--log-driver", "none"]);
    command.args(["--label", owner_label]);
    command.args(["--network", network]);
    // Equal values mean no swap on top of the memory limit.
    command.args(["--memory", &memory, "--memory-swap", &memory]);
    command.args(["--cpus", &limits.cpus.to_string()]);
    command.args(["--pids-limit", &limits.processes.to_string()]);
    command.args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]);
    // `docker cp` gives the files to root, and without capabilities only root can then write to them.
    command.args(["--user", "0:0", "--workdir", WORKSPACE, "--env", "CI=true"]);
    for cache in caches {
        let (source, target) = (cache.source.display(), cache.target.display());
        command.arg("--mount").arg(format!("type=bind,source={source},target={target},readonly"));
    }
    // The container only waits for `docker exec`. Its end is limited, so that it goes away
    // by itself even if touchstone-ci is killed and never started again.
    command.args(["--entrypoint", "sleep", &config.image, &lifetime_seconds(config).to_string()]);
    command
}

fn lifetime_seconds(config: &Config) -> u64 {
    config.limits.step_seconds * config.steps.len() as u64 + LIFETIME_MARGIN_SECONDS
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
    let killed_by = status.signal().unwrap_or_default();
    StepEnding::Failed { exit_code: status.code().unwrap_or(SIGNAL_EXIT_BASE + killed_by) }
}

fn docker<const N: usize>(arguments: [&str; N]) -> Command {
    let mut command = Command::new("docker");
    command.args(arguments);
    command
}

fn run_to_end(command: Command) -> Result<String> {
    let supervision = Supervision { timeout: COMMAND_TIMEOUT, stop: &StopFlag::never() };
    let output = process::run_captured(command, &supervision)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

#[cfg(test)]
mod tests;
