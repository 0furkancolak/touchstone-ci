use anyhow::{Result, ensure};
use std::os::windows::process::CommandExt;
use std::process::Command;

pub fn shell(command_line: &str) -> Command {
    let mut command = Command::new("cmd");
    // With /s, cmd removes the outer quotes and takes everything between them as it is.
    command.raw_arg(format!("/d /s /c \"{command_line}\""));
    command
}

/// `cmd /c` would run the first line and drop the others without a message.
pub fn check_command_line(command_line: &str) -> Result<()> {
    let is_one_line = !command_line.trim_end().contains(['\r', '\n']);
    ensure!(is_one_line, "`notify.run` has several lines, but on Windows cmd only runs one");
    Ok(())
}
