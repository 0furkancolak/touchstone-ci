//! A command together with everything that it starts.

#[cfg(windows)]
mod job;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::ProcessGroup;
#[cfg(windows)]
pub use windows::ProcessGroup;

/// What the command shares with this program. Only Windows makes a difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Console {
    /// The command may write to the terminal.
    Shared,
    /// The command does not need the terminal.
    Own,
}
