use std::process::Command;

pub const PROGRAM: &str = "osascript";

/// The texts are arguments of the script and never part of its code.
const SCRIPT: [&str; 3] =
    ["on run argv", "display notification (item 2 of argv) with title (item 1 of argv)", "end run"];

pub fn command(title: &str, text: &str) -> Command {
    let mut command = Command::new(PROGRAM);
    for line in SCRIPT {
        command.args(["-e", line]);
    }
    command.args([title, text]);
    command
}
