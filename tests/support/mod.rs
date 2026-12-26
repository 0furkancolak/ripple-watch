#![allow(dead_code, unused_imports, reason = "every test file uses a part of it")]

use std::ffi::OsStr;
use std::fs::{self, File};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

const TIMEOUT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// Several debounce periods, long enough for an unwanted run to show up.
const SETTLE_TIME: Duration = Duration::from_millis(700);

/// How a path is quoted in the status lines.
pub const SHOWN_SEPARATOR: &str = if cfg!(windows) { r"\\" } else { "/" };

/// A directory to watch, and a log outside of it where commands leave one line per run.
pub struct Fixture {
    /// The path of `watched` without links.
    root: PathBuf,
    /// Deletes the directory at the end.
    _watched: TempDir,
    outside: TempDir,
}

/// The running program. Dropping it ends the program and its command.
pub struct Watch {
    program: Child,
    output: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let watched = tempfile::tempdir().unwrap();
        Self { root: resolve(watched.path()), _watched: watched, outside: tempfile::tempdir().unwrap() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn write(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Writes the default configuration file, with the path of the log filled in.
    pub fn write_config(&self, text: &str) {
        self.write("ripple-watch.toml", &self.config(text));
    }

    pub fn config(&self, text: &str) -> String {
        self.script(&adapt_config(text))
    }

    /// Turns the text into a script for `sh`, with the path of the log filled in.
    pub fn script(&self, text: &str) -> String {
        adapt_script(text).replace("$LOG", &self.log().to_str().unwrap().replace('\\', "/"))
    }

    /// The same for an option that takes a script for the shell of the system.
    pub fn hook(&self, text: &str) -> String {
        adapt_hook(&self.script(text))
    }

    pub fn clear_log(&self) {
        fs::write(self.log(), "").unwrap();
    }

    pub fn watch(&self, options: &[&str], command: &[&str]) -> Watch {
        self.start(options, command, Stdio::null(), Stdio::null())
    }

    pub fn watch_with_piped_stdout(&self, options: &[&str], command: &[&str]) -> (Watch, ChildStdout) {
        let mut watch = self.start(options, command, Stdio::null(), Stdio::piped());
        let stdout = watch.program.stdout.take().unwrap();
        (watch, stdout)
    }

    /// Finds the programs in `directory` before all others.
    pub fn watch_with_programs(&self, directory: &Path, options: &[&str], command: &[&str]) -> Watch {
        let others = std::env::var_os("PATH").unwrap();
        let directories = std::iter::once(directory.to_path_buf()).chain(std::env::split_paths(&others));
        self.start_with_path(
            &std::env::join_paths(directories).unwrap(),
            options,
            command,
            Stdio::null(),
            Stdio::null(),
        )
    }

    pub fn watch_with_only_programs(&self, directory: &Path, options: &[&str], command: &[&str]) -> Watch {
        self.start_with_path(directory.as_os_str(), options, command, Stdio::null(), Stdio::null())
    }

    fn start(&self, options: &[&str], command: &[&str], stdin: Stdio, stdout: Stdio) -> Watch {
        self.start_with_path(&std::env::var_os("PATH").unwrap(), options, command, stdin, stdout)
    }

    fn start_with_path(
        &self,
        path: &OsStr,
        options: &[&str],
        command: &[&str],
        stdin: Stdio,
        stdout: Stdio,
    ) -> Watch {
        let output = self.outside.path().join("output");
        let mut program = Command::new(env!("CARGO_BIN_EXE_ripple-watch"));
        prepare_for_signals(&mut program);
        let program = program
            .env("PATH", path)
            .args(adapt_options(options))
            .args(command)
            .current_dir(&self.root)
            .stdin(stdin)
            .stdout(stdout)
            .stderr(File::create(&output).unwrap())
            .spawn()
            .unwrap();
        Watch { program, output }
    }

    /// For calls that end by themselves. Returns stdout and the exit code.
    pub fn output_of(&self, arguments: &[&str]) -> (String, Option<i32>) {
        let mut program = Command::new(env!("CARGO_BIN_EXE_ripple-watch"));
        let output = program.args(arguments).current_dir(&self.root).output().unwrap();
        (String::from_utf8(output.stdout).unwrap(), output.status.code())
    }

    /// As `output_of`, with paths that look the same on every system.
    pub fn paths_from(&self, arguments: &[&str]) -> (String, Option<i32>) {
        let (output, code) = self.output_of(arguments);
        (output.replace(MAIN_SEPARATOR, "/"), code)
    }

    pub fn watch_and_log_runs(&self, options: &[&str]) -> Watch {
        self.watch(options, &["sh", "-c", &self.script("echo run >> $LOG")])
    }

    pub fn runs(&self) -> Vec<String> {
        let log = fs::read_to_string(self.log()).unwrap_or_default();
        log.lines().map(str::to_string).collect()
    }

    pub fn wait_for_runs(&self, count: usize) -> Vec<String> {
        wait_until(&format!("{count} runs"), || self.runs().len() >= count);
        self.runs()
    }

    pub fn wait_for_run(&self, line: &str) {
        wait_until(&format!("run {line:?}"), || self.runs().iter().any(|run| run == line));
    }

    pub fn wait_for_run_containing(&self, text: &str) {
        wait_until(&format!("run with {text:?}"), || self.runs().iter().any(|run| run.contains(text)));
    }

    pub fn assert_no_more_runs(&self, count: usize) {
        thread::sleep(SETTLE_TIME);
        assert_eq!(self.runs().len(), count);
    }

    fn log(&self) -> PathBuf {
        self.outside.path().join("log")
    }
}

impl Watch {
    pub fn wait_for_output(&self, text: &str) {
        wait_until(&format!("output {text:?}"), || self.output().contains(text));
    }

    /// Windows speaks of an exit code instead of an exit status.
    pub fn output(&self) -> String {
        fs::read_to_string(&self.output).unwrap().replace("exit code: ", "exit status: ")
    }

    /// Counts the program's inotify watches.
    #[cfg(target_os = "linux")]
    pub fn registered_directories(&self) -> usize {
        let descriptors = fs::read_dir(format!("/proc/{}/fdinfo", self.program.id())).unwrap();
        let details = descriptors.filter_map(|entry| fs::read_to_string(entry.unwrap().path()).ok());
        details.map(|text| text.lines().filter(|line| line.starts_with("inotify wd:")).count()).sum()
    }

    pub fn wait_for_exit(&mut self) -> Option<i32> {
        wait_until("exit", || self.program.try_wait().unwrap().is_some());
        self.program.wait().unwrap().code()
    }

    pub fn interrupt(&mut self, signal: i32) -> Option<i32> {
        send_signal(&self.program, signal);
        self.wait_for_exit()
    }

    /// Ends the program without a chance to clean up.
    pub fn kill(&mut self) {
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if matches!(self.program.try_wait(), Ok(None)) {
            send_signal(&self.program, SIGTERM);
            let _ = self.program.wait();
        }
    }
}

pub fn run_with_closed_stdout(option: &str) -> Option<i32> {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_ripple-watch")).arg(option).stdout(writer).status();
    status.unwrap().code()
}

pub fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(POLL_INTERVAL);
    }
}
