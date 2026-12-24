//! A flag that Ctrl-C and similar signals raise and every long operation looks at.

use anyhow::{Context, Result};
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const SLEEP_SLICE: Duration = Duration::from_millis(50);

#[derive(Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    /// Raised by Ctrl-C, Ctrl-\\, a closed terminal and a plain `kill`.
    pub fn from_signals() -> Result<Self> {
        let flag = Self::default();
        for signal in [SIGINT, SIGQUIT, SIGHUP, SIGTERM] {
            signal_hook::flag::register(signal, Arc::clone(&flag.0)).context("cannot handle stop signals")?;
        }
        Ok(flag)
    }

    /// For work that has to finish even while the program is stopping, such as cleanup.
    pub fn never() -> Self {
        Self::default()
    }

    /// What a signal does, for tests.
    #[cfg(test)]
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
