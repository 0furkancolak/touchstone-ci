//! Runs child processes with a time limit, a stop flag and bounded output.

use crate::stop::StopFlag;
use anyhow::{Context, Result, bail};
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io::{self, PipeReader, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(10);
const MAX_CAPTURED_BYTES: usize = 16 * 1024 * 1024;

pub struct Supervision<'a> {
    pub timeout: Duration,
    pub stop: &'a StopFlag,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ending {
    Exited(ExitStatus),
    TimedOut,
    Stopped,
}

type Sink<'a> = &'a mut (dyn Write + Send);

/// Sends stdout and stderr to the same log, in the order they were written
/// by the command itself.
pub fn run_logged(mut command: Command, supervision: &Supervision, log: Sink) -> Result<Ending> {
    let (reader, writer) = io::pipe()?;
    command.stdout(writer.try_clone()?).stderr(writer);
    supervise(command, supervision, vec![(reader, log)])
}

/// Leaves the output where the caller of this function sent it.
pub fn run_unread(command: Command, supervision: &Supervision) -> Result<Ending> {
    supervise(command, supervision, Vec::new())
}

/// Returns stdout, or an error that carries stderr if the command does not succeed.
pub fn run_captured(command: Command, supervision: &Supervision) -> Result<Vec<u8>> {
    let name = describe(&command);
    let output = capture(command, supervision).with_context(|| format!("cannot run `{name}`"))?;
    match output.ending {
        Ending::Exited(status) if status.success() => Ok(output.stdout),
        Ending::Exited(status) => {
            bail!("`{name}` failed ({status}): {}", String::from_utf8_lossy(&output.stderr).trim())
        }
        Ending::TimedOut => bail!("`{name}` did not finish in {} s", supervision.timeout.as_secs()),
        Ending::Stopped => bail!("`{name}` was interrupted"),
    }
}

pub struct Captured {
    pub ending: Ending,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub fn capture(mut command: Command, supervision: &Supervision) -> Result<Captured> {
    let (stdout_reader, stdout_writer) = io::pipe()?;
    let (stderr_reader, stderr_writer) = io::pipe()?;
    command.stdout(stdout_writer).stderr(stderr_writer);
    let mut stdout = BoundedBuffer::default();
    let mut stderr = BoundedBuffer::default();
    let ending =
        supervise(command, supervision, vec![(stdout_reader, &mut stdout), (stderr_reader, &mut stderr)])?;
    Ok(Captured { ending, stdout: stdout.0, stderr: stderr.0 })
}

/// Program and subcommand only: full argument lists are too long for an error message.
fn describe(command: &Command) -> String {
    let program = command.get_program().to_string_lossy();
    let subcommand = command.get_args().map(|argument| argument.to_string_lossy()).next();
    subcommand.map_or_else(|| program.to_string(), |subcommand| format!("{program} {subcommand}"))
}

fn supervise(
    mut command: Command,
    supervision: &Supervision,
    streams: Vec<(PipeReader, Sink)>,
) -> Result<Ending> {
    // A separate process group keeps the terminal's Ctrl-C away from the child, so that
    // cleanup commands survive it, and lets a kill reach the child's own children.
    command.stdin(Stdio::null()).process_group(0);
    let mut child = command.spawn()?;
    // The command still owns the write ends; readers see the end of output only once they close.
    drop(command);

    thread::scope(|scope| {
        let copies: Vec<_> = streams
            .into_iter()
            .map(|(mut reader, sink)| scope.spawn(move || io::copy(&mut reader, sink)))
            .collect();
        let ending = wait_for_end(&mut child, supervision);
        for copy in copies {
            copy.join().expect("copying output does not panic").context("cannot keep the output")?;
        }
        ending
    })
}

fn wait_for_end(child: &mut Child, supervision: &Supervision) -> Result<Ending> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Ending::Exited(status));
        }
        if supervision.stop.is_raised() {
            kill_group(child)?;
            return Ok(Ending::Stopped);
        }
        if started.elapsed() >= supervision.timeout {
            kill_group(child)?;
            return Ok(Ending::TimedOut);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn kill_group(child: &mut Child) -> Result<()> {
    let group = Pid::from_raw(i32::try_from(child.id())?);
    // Fails only when the group is already gone, and then there is nothing to kill.
    let _ = killpg(group, Signal::SIGKILL);
    child.wait()?;
    Ok(())
}

#[derive(Default)]
struct BoundedBuffer(Vec<u8>);

impl Write for BoundedBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > MAX_CAPTURED_BYTES {
            return Err(io::Error::other("command output is too large"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
