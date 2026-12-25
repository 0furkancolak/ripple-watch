use std::process::Command;

pub const PROGRAM: &str = "notify-send";

pub fn command(title: &str, text: &str) -> Command {
    let mut command = Command::new(PROGRAM);
    command.args(["--", title, text]);
    command
}
