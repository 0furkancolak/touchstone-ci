use super::StopFlag;
use anyhow::{Context, Result};
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use std::sync::Arc;

pub fn raise_on_signals(flag: &StopFlag) -> Result<()> {
    for signal in [SIGINT, SIGQUIT, SIGHUP, SIGTERM] {
        signal_hook::flag::register(signal, Arc::clone(&flag.0)).context("cannot handle stop signals")?;
    }
    Ok(())
}
