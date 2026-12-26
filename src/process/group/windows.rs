use super::Console;
use super::job::Job;
use std::io;
use std::process::{Child, Command};
use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};

/// Everything in it also ends when this program is killed.
pub struct ProcessGroup(Job);

impl ProcessGroup {
    /// A console of its own keeps Ctrl+C and Ctrl+Break away from the command. In a shared console
    /// that is only possible for Ctrl+C.
    pub fn spawn(command: &mut Command, console: Console) -> io::Result<(Child, Self)> {
        let creation_flags = match console {
            Console::Shared => CREATE_NEW_PROCESS_GROUP,
            Console::Own => CREATE_NO_WINDOW,
        };
        let (job, child) = Job::spawn(command, creation_flags)?;
        Ok((child, Self(job)))
    }

    pub fn kill(&self) -> io::Result<()> {
        self.0.kill()
    }

    /// Closing the job also ends everything in it.
    pub fn abandon(self) {
        drop(self.0);
    }

    /// What the ended command left running goes on, as on other systems.
    pub fn release(self) -> io::Result<()> {
        self.0.release()
    }
}
