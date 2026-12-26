use std::ffi::{OsStr, OsString};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::rule::CommandLine;

#[cfg(test)]
mod tests;

const SHELL: &str = "cmd.exe";
/// `/d` leaves out what the registry adds to every cmd, `/s` removes only the outer quotes.
const SHELL_SWITCHES: [&str; 3] = ["/d", "/s", "/c"];

/// What Windows can start by itself. The standard library passes arguments to batch files safely.
const PROGRAM_EXTENSIONS: [&str; 4] = [".exe", ".com", ".bat", ".cmd"];

pub fn shell(script: &str) -> CommandLine {
    let words = SHELL_SWITCHES.into_iter().chain([script.trim()]);
    CommandLine { program: SHELL.into(), arguments: words.map(OsString::from).collect() }
}

/// Refuses what cmd would silently leave out.
pub fn check(command: &CommandLine) -> Result<(), String> {
    let has_several_lines =
        |script: &OsStr| script.as_encoded_bytes().iter().any(|byte| matches!(byte, b'\n' | b'\r'));
    if script_of(command).is_some_and(has_several_lines) {
        return Err("cmd only runs the first line of a script, so on Windows a shell command \
                    has to fit on one line"
            .into());
    }
    Ok(())
}

pub fn command_for(command_line: &CommandLine) -> Command {
    if let Some(script) = script_of(command_line) {
        return shell_command_for(script);
    }
    let program = find(&command_line.program).unwrap_or_else(|| PathBuf::from(&command_line.program));
    let mut command = Command::new(program);
    command.args(&command_line.arguments);
    command
}

pub fn can_find(program: &OsStr) -> bool {
    find(program).is_some()
}

/// `None` if the command does not come from `shell`.
fn script_of(command: &CommandLine) -> Option<&OsStr> {
    let [switches @ .., script] = command.arguments.as_slice() else {
        return None;
    };
    (command.program == SHELL && switches == SHELL_SWITCHES).then_some(script)
}

/// cmd does not understand the usual way of quoting, so it gets the script as it is.
fn shell_command_for(script: &OsStr) -> Command {
    let mut quoted = OsString::from("\"");
    quoted.push(script);
    quoted.push("\"");
    let mut command = Command::new(SHELL);
    command.args(SHELL_SWITCHES).raw_arg(quoted);
    command
}

/// The standard library only finds files that end in `.exe`, but tools such as npm are batch files.
fn find(program: &OsStr) -> Option<PathBuf> {
    let path = Path::new(program);
    let is_plain_name = path.components().count() == 1;
    if !is_plain_name {
        return with_program_extension(path);
    }
    let search_path = std::env::var_os("PATH")?;
    std::env::split_paths(&search_path).find_map(|directory| with_program_extension(&directory.join(program)))
}

fn with_program_extension(path: &Path) -> Option<PathBuf> {
    if path.extension().is_some() && path.is_file() {
        return Some(path.to_path_buf());
    }
    let candidates = PROGRAM_EXTENSIONS.iter().map(|extension| {
        let mut name = path.as_os_str().to_os_string();
        name.push(extension);
        PathBuf::from(name)
    });
    candidates.into_iter().find(|candidate| candidate.is_file())
}
