//! Runs child processes with a time limit, a stop flag and bounded output.

mod group;

use self::group::{Console, ProcessGroup};
use crate::parallel::lock;
use crate::stop::StopFlag;
use anyhow::{Context, Result, bail};
use std::io::{self, PipeReader, PipeWriter, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Mutex;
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
    /// Only with a [`Guard`].
    GuardViolated,
}

type Sink<'a> = &'a mut (dyn Write + Send);

/// A condition that ends a running child, checked now and then and once at its end.
pub struct Guard<'a> {
    pub interval: Duration,
    pub is_violated: &'a (dyn Fn() -> bool + Sync),
}

/// Sends stdout and stderr to the same log, in the order they were written
/// by the command itself.
pub fn run_logged(command: Command, supervision: &Supervision, log: Sink) -> Result<Ending> {
    run_guarded(command, supervision, None, log)
}

/// Like [`run_logged`], with one more reason to end the child.
pub fn run_guarded(
    mut command: Command,
    supervision: &Supervision,
    guard: Option<Guard>,
    log: Sink,
) -> Result<Ending> {
    let (reader, writer) = pipe()?;
    command.stdout(writer.try_clone()?).stderr(writer);
    supervise(command, Stdio::null(), supervision, guard, vec![(reader, log)])
}

/// Leaves the output where the caller of this function sent it.
pub fn run_unread(command: Command, supervision: &Supervision) -> Result<Ending> {
    supervise(command, Stdio::null(), supervision, None, Vec::new())
}

/// Returns stdout, or an error that carries stderr if the command does not succeed.
pub fn run_captured(command: Command, supervision: &Supervision) -> Result<Vec<u8>> {
    run_captured_from(command, Stdio::null(), supervision)
}

/// Like [`run_captured`], while `write_input` writes what the command reads from stdin.
pub fn run_with_input(
    command: Command,
    supervision: &Supervision,
    write_input: impl FnOnce(PipeWriter) -> Result<()> + Send,
) -> Result<()> {
    let (reader, writer) = pipe()?;
    thread::scope(|scope| {
        let writing = scope.spawn(move || write_input(writer));
        let output = run_captured_from(command, reader.into(), supervision);
        let written = writing.join().expect("writing the input does not panic");
        // A command that fails also stops reading, so its own error is the one that explains more.
        output?;
        written.context("cannot write the input")
    })
}

fn run_captured_from(command: Command, input: Stdio, supervision: &Supervision) -> Result<Vec<u8>> {
    let name = describe(&command);
    let output = capture_from(command, input, supervision).with_context(|| format!("cannot run `{name}`"))?;
    check_success(&name, &output.ending, &output.stderr, supervision)?;
    Ok(output.stdout)
}

/// Sends stdout to `target`, with the same errors as [`run_captured`].
pub fn run_to_writer(mut command: Command, supervision: &Supervision, target: Sink) -> Result<()> {
    let name = describe(&command);
    let (stdout_reader, stdout_writer) = pipe()?;
    let (stderr_reader, stderr_writer) = pipe()?;
    command.stdout(stdout_writer).stderr(stderr_writer);
    let mut stderr = BoundedBuffer::default();
    let ending = supervise(
        command,
        Stdio::null(),
        supervision,
        None,
        vec![(stdout_reader, target), (stderr_reader, &mut stderr)],
    )?;
    check_success(&name, &ending, &stderr.0, supervision)
}

fn check_success(name: &str, ending: &Ending, stderr: &[u8], supervision: &Supervision) -> Result<()> {
    match ending {
        Ending::Exited(status) if status.success() => Ok(()),
        Ending::Exited(status) => {
            bail!("`{name}` failed ({status}): {}", String::from_utf8_lossy(stderr).trim())
        }
        Ending::TimedOut => bail!("`{name}` did not finish in {} s", supervision.timeout.as_secs()),
        Ending::Stopped | Ending::GuardViolated => bail!("`{name}` was interrupted"),
    }
}

pub struct Captured {
    pub ending: Ending,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub fn capture(command: Command, supervision: &Supervision) -> Result<Captured> {
    capture_from(command, Stdio::null(), supervision)
}

fn capture_from(mut command: Command, input: Stdio, supervision: &Supervision) -> Result<Captured> {
    let (stdout_reader, stdout_writer) = pipe()?;
    let (stderr_reader, stderr_writer) = pipe()?;
    command.stdout(stdout_writer).stderr(stderr_writer);
    let mut stdout = BoundedBuffer::default();
    let mut stderr = BoundedBuffer::default();
    let ending = supervise(
        command,
        input,
        supervision,
        None,
        vec![(stdout_reader, &mut stdout), (stderr_reader, &mut stderr)],
    )?;
    Ok(Captured { ending, stdout: stdout.0, stderr: stderr.0 })
}

/// Program and subcommand only: full argument lists are too long for an error message.
fn describe(command: &Command) -> String {
    let program = command.get_program().to_string_lossy();
    let subcommand = command.get_args().map(|argument| argument.to_string_lossy()).next();
    subcommand.map_or_else(|| program.to_string(), |subcommand| format!("{program} {subcommand}"))
}

/// macOS creates a pipe and marks it as closed on exec in two steps. A child that another thread
/// starts in between would keep the pipe open, and its reader would wait for that child too.
static PIPE_OR_SPAWN: Mutex<()> = Mutex::new(());

fn pipe() -> io::Result<(PipeReader, PipeWriter)> {
    let _alone = lock(&PIPE_OR_SPAWN);
    io::pipe()
}

fn spawn(command: &mut Command, console: Console) -> io::Result<(Child, ProcessGroup)> {
    let _alone = lock(&PIPE_OR_SPAWN);
    ProcessGroup::spawn(command, console)
}

fn supervise(
    mut command: Command,
    input: Stdio,
    supervision: &Supervision,
    guard: Option<Guard>,
    streams: Vec<(PipeReader, Sink)>,
) -> Result<Ending> {
    // Only a command whose output nobody reads here can write to the terminal.
    let console = if streams.is_empty() { Console::Shared } else { Console::Own };
    command.stdin(input);
    // The group keeps the terminal's Ctrl-C away from the child, so that cleanup commands survive
    // it, and lets a kill reach the child's own children.
    let (mut child, group) = spawn(&mut command, console)?;
    // The command still owns the write ends; readers see the end of output only once they close.
    drop(command);

    thread::scope(|scope| {
        let copies: Vec<_> = streams
            .into_iter()
            .map(|(mut reader, sink)| scope.spawn(move || io::copy(&mut reader, sink)))
            .collect();
        let ending = wait_for_end(&mut child, &group, supervision, guard);
        let group = match ending {
            Ok(_) => Some(group),
            Err(_) => {
                abandon(&mut child, group);
                None
            }
        };
        for copy in copies {
            copy.join().expect("copying output does not panic").context("cannot keep the output")?;
        }
        if let (Some(group), Ok(Ending::Exited(_))) = (group, &ending) {
            group.release()?;
        }
        ending
    })
}

fn wait_for_end(
    child: &mut Child,
    group: &ProcessGroup,
    supervision: &Supervision,
    guard: Option<Guard>,
) -> Result<Ending> {
    let started = Instant::now();
    let mut last_check = started;
    loop {
        if let Some(status) = child.try_wait()? {
            let is_violated = guard.is_some_and(|guard| (guard.is_violated)());
            return Ok(if is_violated { Ending::GuardViolated } else { Ending::Exited(status) });
        }
        if let Some(guard) = &guard
            && last_check.elapsed() >= guard.interval
        {
            if (guard.is_violated)() {
                kill_group(child, group)?;
                return Ok(Ending::GuardViolated);
            }
            last_check = Instant::now();
        }
        if supervision.stop.is_raised() {
            kill_group(child, group)?;
            return Ok(Ending::Stopped);
        }
        if started.elapsed() >= supervision.timeout {
            kill_group(child, group)?;
            return Ok(Ending::TimedOut);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Without this, the readers of the output would wait for a child that could not be ended properly.
/// On Windows the end of the group also ends everything in it.
fn abandon(child: &mut Child, group: ProcessGroup) {
    drop(group);
    let _ = child.kill();
    let _ = child.wait();
}

fn kill_group(child: &mut Child, group: &ProcessGroup) -> Result<()> {
    group.kill()?;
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
