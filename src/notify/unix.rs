use anyhow::Result;
use std::process::Command;

pub fn shell(command_line: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", command_line]);
    command
}

/// `sh` runs a text of any shape.
pub fn check_command_line(_command_line: &str) -> Result<()> {
    Ok(())
}
