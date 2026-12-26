//! Lets the tests with scripts for `sh` run on Windows, with the `sh` that comes with Git.
//!
//! What only Windows has, such as cmd and Ctrl+Break, is tested in `tests/windows.rs`.

use std::ffi::OsString;
use std::fs::File;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Console::{AllocConsole, CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

use super::{Fixture, Watch};

/// Only Ctrl+Break can be sent to a single program, and it stands for both.
pub const SIGINT: i32 = 21;
pub const SIGTERM: i32 = 21;

const UNTIL_AN_ENDED_PROCESS_IS_GONE: Duration = Duration::from_secs(1);

/// Everything that asks the program to end, with the exit code that follows.
pub const END_SIGNALS: [(i32, i32); 1] = [(SIGTERM, 149)];

/// The `sh` of Git does not end after Ctrl+Break, so the tests would wait for the default time.
const GRACE_OPTIONS: [&str; 2] = ["--grace", "100"];
const GRACE_SETTING: &str = "grace = 100\n";

/// The `sh` of Git counts processes in its own way. The number that Windows uses is only final once
/// `sleep` has replaced the copy of the shell that starts it.
const WINPID: &str = "winpid() { until grep -q sleep /proc/$1/cmdline; do sleep 0.1; done; \
                      cat /proc/$1/winpid; }; ";

impl Fixture {
    /// A program that runs `script`, which has to mean the same in cmd.
    pub fn write_program(&self, name: &str, script: &str) {
        self.write(&format!("{name}.cmd"), &format!("@{}\r\n", self.script(script)));
    }

    pub fn watch_with_input(&self, console: File, options: &[&str], command: &[&str]) -> Watch {
        self.start(options, command, console.into(), Stdio::null())
    }
}

/// Without the prefix that only a few programs understand.
pub fn resolve(path: &Path) -> PathBuf {
    let resolved = path.canonicalize().unwrap();
    resolved.to_str().unwrap().trim_start_matches(r"\\?\").into()
}

pub fn adapt_options(options: &[&str]) -> Vec<OsString> {
    let has_grace = options.iter().any(|option| option.starts_with("--grace"));
    let grace = if options.first() == Some(&"run") || has_grace { &[][..] } else { &GRACE_OPTIONS };
    grace.iter().chain(options).map(OsString::from).collect()
}

/// Commands that are a text would run with cmd, so they are handed to `sh`.
pub fn adapt_config(text: &str) -> String {
    let mut adapted = String::new();
    for line in text.lines() {
        match line.trim_start().strip_prefix("command = ") {
            Some(script) if script.starts_with(['"', '\'']) => {
                adapted += &format!("command = [\"sh\", \"-c\", {script}]\n");
            }
            _ => adapted += &format!("{line}\n"),
        }
        if line.trim() == "[[rule]]" {
            adapted += GRACE_SETTING;
        }
    }
    adapted
}

pub fn adapt_script(text: &str) -> String {
    // A process of Windows cannot be replaced by another one.
    let script = text.replace("exec sleep", "sleep").replace("$$", "$(cat /proc/$$/winpid)");
    if !script.contains("$!") {
        return script;
    }
    let script = script.replace("$!", "$(winpid $!)");
    match script.split_once("command = ") {
        // The function has to be a part of every command in a configuration file.
        Some(_) => prefix_commands(&script),
        None => format!("{WINPID}{script}"),
    }
}

fn prefix_commands(config: &str) -> String {
    let start = "[\"sh\", \"-c\", ";
    config
        .replace(&format!("{start}'''"), &format!("{start}'''{WINPID}"))
        .replace(&format!("{start}\""), &format!("{start}\"{WINPID}"))
}

pub fn adapt_hook(script: &str) -> String {
    format!("sh -c \"{}\"", script.replace('"', "\\\""))
}

pub fn prepare_for_signals(program: &mut Command) {
    // Ctrl+Break travels through a console. This fails if there is one already, which is fine.
    // SAFETY: the call takes nothing.
    unsafe { AllocConsole() };
    program.creation_flags(CREATE_NEW_PROCESS_GROUP);
}

pub fn send_signal(program: &Child, _signal: i32) {
    // SAFETY: the call takes plain integers and the handle of the child is still open.
    let result = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, program.id()) };
    assert_ne!(result, 0, "{}", std::io::Error::last_os_error());
}

/// Windows lists an ended process until nobody has a handle to it any more, so one look is not
/// enough.
pub fn is_running(process: &str) -> bool {
    let deadline = Instant::now() + UNTIL_AN_ENDED_PROCESS_IS_GONE;
    while is_listed(process) {
        if Instant::now() >= deadline {
            return true;
        }
        thread::sleep(super::POLL_INTERVAL);
    }
    false
}

fn is_listed(process: &str) -> bool {
    let filter = format!("PID eq {process}");
    let output = Command::new("tasklist").args(["/nh", "/fo", "csv", "/fi", &filter]).output().unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{process}\""))
}
