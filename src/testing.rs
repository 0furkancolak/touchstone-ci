//! Helpers for unit tests.

#[path = "../tests/support/repository.rs"]
mod repository;

pub use repository::TestRepository;

use crate::config::Config;
use crate::container::{ContainerId, ContainerRunner, Job, StepEnding};
use crate::git::{CommitId, Repository};
use crate::parallel::Slots;
use crate::pipeline::Pipeline;
use crate::progress::{Labels, PlainProgress};
use crate::stop::StopFlag;
use crate::store::{StepOutput, Store, StoreLock};
use anyhow::{Result, bail, ensure};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub fn commit_id(text: &str) -> CommitId {
    CommitId::try_from(text.to_owned()).unwrap()
}

/// Values that a fake shares with the threads of the code under test.
#[derive(Default)]
pub struct Shared<T>(Mutex<T>);

impl<T> Shared<T> {
    pub fn borrow(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap()
    }

    pub fn set(&self, value: T) {
        *self.borrow() = value;
    }
}

impl<T: Copy> Shared<T> {
    pub fn get(&self) -> T {
        *self.borrow()
    }
}

impl<T: Default> Shared<T> {
    pub fn take(&self) -> T {
        std::mem::take(&mut self.borrow())
    }
}

/// Understands the scripts `pass`, `fail`, `hang`, `fill`, `stop`, `break` and `break and stop`.
#[derive(Default)]
pub struct FakeRunner {
    pub stop: StopFlag,
    pub refuses_to_start: Shared<bool>,
    pub scripts: Shared<Vec<String>>,
    pub images: Shared<Vec<String>>,
    /// The content of `file.txt` in each started container.
    pub sources: Shared<Vec<String>>,
    pub running_containers: Shared<usize>,
}

impl ContainerRunner for FakeRunner {
    fn start(&self, job: &Job, source: &Path, _log: &mut (dyn Write + Send)) -> Result<ContainerId> {
        *self.running_containers.borrow() += 1;
        self.images.borrow().push(job.image.to_owned());
        if self.refuses_to_start.get() || job.image == "refused" {
            bail!("no space for a container");
        }
        self.sources.borrow().push(fs::read_to_string(source.join("file.txt")).unwrap_or_default());
        Ok(ContainerId("fake".to_owned()))
    }

    fn run_step(&self, _: &ContainerId, script: &str, log: &mut (dyn Write + Send)) -> Result<StepEnding> {
        self.scripts.borrow().push(script.to_owned());
        writeln!(log, "output of {script}")?;
        Ok(match script {
            "pass" => StepEnding::Passed,
            "fail" => StepEnding::Failed { exit_code: 7 },
            "hang" => StepEnding::TimedOut,
            "fill" => StepEnding::DiskFull,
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

    /// Knows one file, `out/report.txt`.
    fn copy_out(&self, _: &ContainerId, path: &str, archive: &mut (dyn Write + Send)) -> Result<()> {
        ensure!(path == "out/report.txt", "no such file {path}");
        let mut header = tar::Header::new_gnu();
        header.set_size(6);
        header.set_mode(0o644);
        let mut builder = tar::Builder::new(archive);
        builder.append_data(&mut header, "report.txt", &b"report"[..])?;
        Ok(builder.finish()?)
    }

    fn remove_containers(&self, _: &Job) -> Result<()> {
        let mut running = self.running_containers.borrow();
        *running = running.saturating_sub(1);
        Ok(())
    }
}

/// Everything a pipeline needs, on a throwaway repository.
pub struct Fixture {
    pub files: TestRepository,
    pub repository: Repository,
    pub store: Store,
    pub config: Config,
    pub runner: FakeRunner,
    pub slots: Slots,
    _lock: StoreLock,
}

impl Fixture {
    pub fn with_steps(scripts: &[&str]) -> Self {
        let step = |script| format!("[[steps]]\nname = '{script}'\nrun = '{script}'\n");
        let steps: String = scripts.iter().map(step).collect();
        Self::with_config(&format!("image = 'fake'\n{steps}"))
    }

    pub fn with_config(config: &str) -> Self {
        let files = TestRepository::new();
        let repository = Repository::open(files.path()).unwrap();
        let store = Store::of(&repository);
        let lock = store.lock().unwrap();
        let config = Config::parse(config).unwrap();
        let (runner, slots) = (FakeRunner::default(), Slots::new(1));
        Self { files, repository, store, config, runner, slots, _lock: lock }
    }

    pub fn pipeline(&self) -> Pipeline<'_, FakeRunner> {
        Pipeline {
            repository: &self.repository,
            store: &self.store,
            config: &self.config,
            runner: &self.runner,
            stop: &self.runner.stop,
            output: StepOutput::LogOnly,
            progress: &PlainProgress { labels: Labels::Hidden },
            slots: &self.slots,
        }
    }

    pub fn commit_file(&self, content: &str) -> CommitId {
        self.files.write("file.txt", content);
        commit_id(&self.files.commit(content))
    }
}
