//! A flag that Ctrl-C and similar signals raise and every long operation looks at.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use self::unix::raise_on_signals;
#[cfg(windows)]
use self::windows::raise_on_signals;
use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const SLEEP_SLICE: Duration = Duration::from_millis(50);

#[derive(Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    /// Raised by Ctrl-C, Ctrl-\\, a closed terminal and a plain `kill`. On Windows by Ctrl+C,
    /// Ctrl+Break and a closed window.
    pub fn from_signals() -> Result<Self> {
        let flag = Self::default();
        raise_on_signals(&flag)?;
        Ok(flag)
    }

    /// For work that has to finish even while the program is stopping, such as cleanup.
    pub fn never() -> Self {
        Self::default()
    }

    pub fn raise(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_raised(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    pub fn sleep(&self, duration: Duration) {
        let started = Instant::now();
        while !self.is_raised() && started.elapsed() < duration {
            thread::sleep(SLEEP_SLICE.min(duration));
        }
    }
}
