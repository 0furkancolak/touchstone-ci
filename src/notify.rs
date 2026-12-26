//! Runs the user's own command after a result.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use self::unix::check_command_line;
#[cfg(unix)]
use self::unix::shell;
#[cfg(windows)]
pub use self::windows::check_command_line;
#[cfg(windows)]
use self::windows::shell;
use crate::local::NotifySettings;
use crate::process::{self, Ending, Supervision};
use crate::stop::StopFlag;
use crate::store::RunRecord;
use anyhow::{Result, bail};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub struct Notifier<'a> {
    pub settings: &'a NotifySettings,
    /// The command does not start in the working tree, where commits decide which files exist.
    pub directory: &'a Path,
    pub stop: &'a StopFlag,
    pub errors: ErrorOutput,
}

/// Where the command's stderr goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorOutput {
    Terminal,
    /// It would write into the live screen.
    Hidden,
}

impl Notifier<'_> {
    pub fn send(&self, record: &RunRecord) -> Result<()> {
        let supervision =
            Supervision { timeout: Duration::from_secs(self.settings.timeout_seconds), stop: self.stop };
        match process::run_unread(self.command(record), &supervision)? {
            Ending::Exited(status) if status.success() => Ok(()),
            Ending::Exited(status) => bail!("failed ({status})"),
            Ending::TimedOut => bail!("did not finish in {} s", self.settings.timeout_seconds),
            Ending::Stopped | Ending::GuardViolated => bail!("was interrupted"),
        }
    }

    /// The commit subject is left out on purpose. Whoever writes a commit chooses it, and a
    /// command such as `osascript -e "... $SUBJECT"` would run it as code.
    fn command(&self, record: &RunRecord) -> Command {
        let mut command = shell(&self.settings.run);
        command.current_dir(self.directory);
        command.env("TOUCHSTONE_CI_COMMIT", record.commit.as_str());
        // Same spelling as in `list --json`.
        command.env("TOUCHSTONE_CI_RESULT", record.status.name().replace(' ', "-"));
        command.env("TOUCHSTONE_CI_SECONDS", (record.duration_ms / 1000).to_string());
        command.stdout(Stdio::null());
        if self.errors == ErrorOutput::Hidden {
            command.stderr(Stdio::null());
        }
        command
    }
}
