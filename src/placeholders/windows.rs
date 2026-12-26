//! The shells of Windows, which take code in their own ways.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use crate::rule::CommandLine;

#[cfg(test)]
mod tests;

/// Everything after one of these belongs to the code of cmd.
const CMD_CODE_SWITCHES: [&str; 3] = ["/c", "/k", "/r"];
/// PowerShell takes a script file after this option or a shorter form of it. Everything else that
/// is not an option is code.
const POWERSHELL_FILE_OPTION: &str = "-file";

pub fn code_arguments(command: &CommandLine) -> &[OsString] {
    let arguments = command.arguments.as_slice();
    if is_program(&command.program, "cmd") {
        let start = arguments.iter().position(starts_cmd_code).unwrap_or(arguments.len());
        return &arguments[start..];
    }
    if is_program(&command.program, "powershell") || is_program(&command.program, "pwsh") {
        let end = arguments.iter().position(names_script_file).unwrap_or(arguments.len());
        return &arguments[..end];
    }
    &[]
}

/// Windows ignores the case, and the extension may be left out.
pub fn is_program(word: &OsStr, name: &str) -> bool {
    Path::new(word).file_stem().is_some_and(|stem| stem.eq_ignore_ascii_case(name))
}

/// Other switches may stand before it in the same word, as in `/d/c`, and the code may follow it
/// without a space.
fn starts_cmd_code(argument: &OsString) -> bool {
    let argument = argument.to_string_lossy().to_ascii_lowercase();
    CMD_CODE_SWITCHES.iter().any(|switch| argument.contains(switch))
}

fn names_script_file(argument: &OsString) -> bool {
    let argument = argument.to_string_lossy().to_ascii_lowercase();
    argument.len() > 1 && POWERSHELL_FILE_OPTION.starts_with(&argument)
}
