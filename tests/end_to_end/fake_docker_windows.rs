//! Windows only finds programs that end in `.exe`, so this one hands everything to
//! `fake_docker.sh`. The tests compile it.

use std::env;
use std::process::{Command, exit};

fn main() {
    let script = env::var_os("FAKE_DOCKER_SCRIPT").expect("the tests set the path of the script");
    let mut shell = Command::new("sh");
    // Without this, `ln -s` of Git for Windows makes copies.
    shell.env("MSYS", "winsymlinks:sys");
    let status = shell.arg(script).args(env::args_os().skip(1)).status();
    exit(status.expect("Git for Windows has a shell").code().unwrap_or(1));
}
