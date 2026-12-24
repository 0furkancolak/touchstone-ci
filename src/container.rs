//! The boundary between the CI logic and the container engine.

use anyhow::Result;
use std::io::Write;
use std::path::Path;

/// Runs steps in one container at a time. All steps of a commit share that container,
/// so a later step sees the files an earlier one produced.
pub trait ContainerRunner {
    /// Starts a container that holds a copy of `source`.
    fn start(&self, source: &Path, log: &mut (dyn Write + Send)) -> Result<ContainerId>;

    fn run_step(
        &self,
        container: &ContainerId,
        script: &str,
        log: &mut (dyn Write + Send),
    ) -> Result<StepEnding>;

    /// Removes every container this program created for the repository, running or not,
    /// and returns how many there were.
    fn remove_containers(&self) -> Result<usize>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct ContainerId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepEnding {
    Passed,
    Failed { exit_code: i32 },
    TimedOut,
    Interrupted,
}
