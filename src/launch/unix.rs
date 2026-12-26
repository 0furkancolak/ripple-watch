use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use crate::rule::CommandLine;

pub fn shell(script: &str) -> CommandLine {
    CommandLine { program: "sh".into(), arguments: vec!["-c".into(), script.into()] }
}

/// The shell takes every script.
pub fn check(_command: &CommandLine) -> Result<(), String> {
    Ok(())
}

pub fn command_for(command_line: &CommandLine) -> Command {
    let mut command = Command::new(&command_line.program);
    command.args(&command_line.arguments);
    command
}

/// Looks where starting the program would look.
pub fn can_find(program: &OsStr) -> bool {
    if program.as_bytes().contains(&b'/') {
        return is_executable(Path::new(program));
    }
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&search_path).any(|directory| is_executable(&directory.join(program)))
}

fn is_executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}
