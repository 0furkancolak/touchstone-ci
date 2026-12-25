//! The boundary between the CI logic and the container engine.

use anyhow::Result;
use std::io::Write;
use std::path::Path;

/// One commit in one image. All steps of a job share one container,
/// so a later step sees the files an earlier one produced.
pub struct Job<'a> {
    /// Unique among the jobs that run at the same time.
    pub name: String,
    pub image: &'a str,
}

/// Used by several threads at once, each with its own job.
pub trait ContainerRunner: Sync {
    /// Starts a container that holds a copy of `source`.
    fn start(&self, job: &Job, source: &Path, log: &mut (dyn Write + Send)) -> Result<ContainerId>;

    fn run_step(
        &self,
        container: &ContainerId,
        script: &str,
        log: &mut (dyn Write + Send),
    ) -> Result<StepEnding>;

    /// Writes a tar archive of a file or directory of the workspace.
    fn copy_out(&self, container: &ContainerId, path: &str, archive: &mut (dyn Write + Send)) -> Result<()>;

    /// Removes every container this program created for the job, running or not.
    fn remove_containers(&self, job: &Job) -> Result<()>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct ContainerId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepEnding {
    Passed,
    Failed { exit_code: i32 },
    TimedOut,
    DiskFull,
    Interrupted,
}
