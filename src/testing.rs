//! Helpers for unit tests.

#[path = "../tests/support/repository.rs"]
mod repository;

pub use repository::TestRepository;

use crate::config::Config;
use crate::container::{ContainerId, ContainerRunner, StepEnding};
use crate::git::{CommitId, Repository};
use crate::pipeline::Pipeline;
use crate::stop::StopFlag;
use crate::store::{StepOutput, Store, StoreLock};
use anyhow::{Result, bail};
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Write;
use std::path::Path;

pub fn commit_id(text: &str) -> CommitId {
    CommitId::try_from(text.to_owned()).unwrap()
}

/// Understands the scripts `pass`, `fail`, `hang`, `stop`, `break` and `break and stop`.
#[derive(Default)]
pub struct FakeRunner {
    pub stop: StopFlag,
    pub refuses_to_start: Cell<bool>,
    pub scripts: RefCell<Vec<String>>,
    /// The content of `file.txt` in each started container.
    pub sources: RefCell<Vec<String>>,
    pub running_containers: Cell<usize>,
}

impl ContainerRunner for FakeRunner {
    fn start(&self, source: &Path, _log: &mut (dyn Write + Send)) -> Result<ContainerId> {
        self.running_containers.set(self.running_containers.get() + 1);
        if self.refuses_to_start.get() {
            bail!("no space for a container");
        }
        self.sources.borrow_mut().push(fs::read_to_string(source.join("file.txt")).unwrap_or_default());
        Ok(ContainerId("fake".to_owned()))
    }

    fn run_step(&self, _: &ContainerId, script: &str, log: &mut (dyn Write + Send)) -> Result<StepEnding> {
        self.scripts.borrow_mut().push(script.to_owned());
        writeln!(log, "output of {script}")?;
        Ok(match script {
            "pass" => StepEnding::Passed,
            "fail" => StepEnding::Failed { exit_code: 7 },
            "hang" => StepEnding::TimedOut,
            "stop" => {
                self.stop.raise();
                StepEnding::Interrupted
            }
            "break and stop" => {
                self.stop.raise();
                bail!("the container engine broke while stopping")
            }
            _ => bail!("the container engine broke"),
        })
    }

    fn remove_containers(&self) -> Result<usize> {
        Ok(self.running_containers.take())
    }
}

/// Everything a pipeline needs, on a throwaway repository.
pub struct Fixture {
    pub files: TestRepository,
    pub repository: Repository,
    pub store: Store,
    pub config: Config,
    pub runner: FakeRunner,
    _lock: StoreLock,
}

impl Fixture {
    pub fn with_steps(scripts: &[&str]) -> Self {
        let files = TestRepository::new();
        let repository = Repository::open(files.path()).unwrap();
        let store = Store::of(&repository);
        let lock = store.lock().unwrap();
        let steps: String = scripts
            .iter()
            .map(|script| format!("[[steps]]\nname = '{script}'\nrun = '{script}'\n"))
            .collect();
        let config = Config::parse(&format!("image = 'fake'\n{steps}")).unwrap();
        Self { files, repository, store, config, runner: FakeRunner::default(), _lock: lock }
    }

    pub fn pipeline(&self) -> Pipeline<'_, FakeRunner> {
        Pipeline {
            repository: &self.repository,
            store: &self.store,
            config: &self.config,
            runner: &self.runner,
            stop: &self.runner.stop,
            output: StepOutput::LogOnly,
        }
    }

    pub fn commit_file(&self, content: &str) -> CommitId {
        self.files.write("file.txt", content);
        commit_id(&self.files.commit(content))
    }
}
