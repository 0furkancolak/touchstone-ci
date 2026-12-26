use super::Console;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

pub struct ProcessGroup(Pid);

impl ProcessGroup {
    /// A separate process group keeps the terminal's Ctrl-C away from the command.
    pub fn spawn(command: &mut Command, _console: Console) -> io::Result<(Child, Self)> {
        let child = command.process_group(0).spawn()?;
        let group = Pid::from_raw(i32::try_from(child.id()).map_err(io::Error::other)?);
        Ok((child, Self(group)))
    }

    pub fn kill(&self) -> io::Result<()> {
        // Fails only when the group is already gone, and then there is nothing to kill.
        let _ = killpg(self.0, Signal::SIGKILL);
        Ok(())
    }

    /// Nothing holds the processes here.
    pub fn abandon(self) {}

    /// What the ended command left running goes on. Nothing holds it here.
    pub fn release(self) -> io::Result<()> {
        Ok(())
    }
}
