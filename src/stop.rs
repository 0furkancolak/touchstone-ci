//! A flag that Ctrl-C raises and every long operation looks at.

use anyhow::{Context, Result};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const SLEEP_SLICE: Duration = Duration::from_millis(50);

#[derive(Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    /// Raised by SIGINT, SIGTERM and SIGHUP.
    pub fn from_signals() -> Result<Self> {
        let flag = Self::default();
        let raised_by_handler = flag.clone();
        ctrlc::set_handler(move || raised_by_handler.raise()).context("cannot install the Ctrl-C handler")?;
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
