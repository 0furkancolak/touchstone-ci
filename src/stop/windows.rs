use super::StopFlag;
use anyhow::{Context, Result};
use std::io;
use std::sync::OnceLock;
use std::thread;
use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::core::BOOL;

const HANDLED: BOOL = 1;

/// Windows gives the handler nothing that could lead to the flag.
static RAISED_BY_CONSOLE: OnceLock<StopFlag> = OnceLock::new();

pub fn raise_on_signals(flag: &StopFlag) -> Result<()> {
    let is_first = RAISED_BY_CONSOLE.set(flag.clone()).is_ok();
    anyhow::ensure!(is_first, "stop signals are already handled");
    // SAFETY: the handler is a function that lives as long as the program.
    match unsafe { SetConsoleCtrlHandler(Some(handle), 1) } {
        0 => Err(io::Error::last_os_error()).context("cannot handle stop signals"),
        _ => Ok(()),
    }
}

/// Windows calls this on a thread of its own.
unsafe extern "system" fn handle(event: u32) -> BOOL {
    if let Some(flag) = RAISED_BY_CONSOLE.get() {
        flag.raise();
    }
    if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        wait_for_end_of_program();
    }
    HANDLED
}

/// After a closed window or a logoff Windows ends the program as soon as the handler returns, and
/// after a few seconds anyway. Until then the containers can be removed.
fn wait_for_end_of_program() -> ! {
    loop {
        thread::park();
    }
}
