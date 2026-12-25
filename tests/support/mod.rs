#![expect(dead_code, reason = "every test file uses a part of it")]

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;

const TIMEOUT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// Several debounce periods, long enough for an unwanted run to show up.
const SETTLE_TIME: Duration = Duration::from_millis(700);

/// A directory to watch, and a log outside of it where commands leave one line per run.
pub struct Fixture {
    watched: TempDir,
    outside: TempDir,
}

/// The running program. Dropping it ends the program and its command.
pub struct Watch {
    program: Child,
    output: PathBuf,
}

/// The program with the other end of its terminal.
pub struct Terminal {
    pub watch: Watch,
    controller: File,
    /// Keeps the terminal alive after the program has ended.
    user_side: File,
    screen: Vec<u8>,
}

/// How a terminal hands typed text over.
#[derive(Debug, PartialEq)]
pub enum Mode {
    Lines,
    SingleKeys,
}

impl Fixture {
    pub fn new() -> Self {
        Self { watched: tempfile::tempdir().unwrap(), outside: tempfile::tempdir().unwrap() }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.watched.path().join(name)
    }

    pub fn write(&self, name: &str, content: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn set_mode(&self, name: &str, mode: u32) {
        fs::set_permissions(self.path(name), fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Moves the finished file into place, so that it is never executed while still open.
    pub fn write_executable(&self, name: &str, content: &str) {
        let draft = self.outside.path().join(name);
        fs::write(&draft, content).unwrap();
        fs::set_permissions(&draft, fs::Permissions::from_mode(0o755)).unwrap();
        fs::rename(draft, self.path(name)).unwrap();
    }

    /// Writes the default configuration file, with the path of the log filled in.
    pub fn write_config(&self, text: &str) {
        self.write("ripple-watch.toml", &self.script(text));
    }

    /// Fills in the path of the log.
    pub fn script(&self, text: &str) -> String {
        text.replace("$LOG", self.log().to_str().unwrap())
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

    /// Runs the program with a terminal as stdin and stdout.
    pub fn watch_in_terminal(&self, options: &[&str], command: &[&str]) -> Terminal {
        let (controller, terminal) = open_terminal();
        let stdin = terminal.try_clone().unwrap();
        let user_side = terminal.try_clone().unwrap();
        let watch = self.start(options, command, stdin.into(), terminal.into());
        Terminal { watch, controller, user_side, screen: Vec::new() }
    }

    /// Finds the programs in `directory` before all others.
    pub fn watch_with_programs(&self, directory: &Path, options: &[&str], command: &[&str]) -> Watch {
        let path = format!("{}:{}", directory.display(), std::env::var("PATH").unwrap());
        self.start_with_path(path.as_ref(), options, command, Stdio::null(), Stdio::null())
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
        let program = Command::new(env!("CARGO_BIN_EXE_ripple-watch"))
            .env("PATH", path)
            .args(options)
            .args(command)
            .current_dir(self.watched.path())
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
        let output = program.args(arguments).current_dir(self.watched.path()).output().unwrap();
        (String::from_utf8(output.stdout).unwrap(), output.status.code())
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

    pub fn output(&self) -> String {
        fs::read_to_string(&self.output).unwrap()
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
        self.send(signal);
        self.wait_for_exit()
    }

    fn send(&self, signal: i32) {
        // SAFETY: kill takes plain integers and the child has not been waited for yet.
        unsafe { libc::kill(self.program.id() as i32, signal) };
    }
}

impl Terminal {
    pub fn type_text(&mut self, text: &str) {
        self.controller.write_all(text.as_bytes()).unwrap();
    }

    pub fn screen(&self) -> String {
        String::from_utf8_lossy(&self.screen).into_owned()
    }

    pub fn wait_for_screen(&mut self, text: &str) {
        wait_until(&format!("{text:?} on the screen"), || {
            self.read_screen();
            self.screen().contains(text)
        });
    }

    pub fn wait_for_mode(&self, expected: Mode) {
        wait_until(&format!("{expected:?}"), || self.mode() == expected);
    }

    fn mode(&self) -> Mode {
        let mut mode = MaybeUninit::uninit();
        // SAFETY: tcgetattr fills in the whole structure if it succeeds.
        let mode: libc::termios = unsafe {
            assert_eq!(libc::tcgetattr(self.user_side.as_raw_fd(), mode.as_mut_ptr()), 0);
            mode.assume_init()
        };
        if mode.c_lflag & libc::ICANON == 0 { Mode::SingleKeys } else { Mode::Lines }
    }

    fn read_screen(&mut self) {
        let mut buffer = [0; 4096];
        // The controller does not block, an error means that there is nothing new.
        while let Ok(length @ 1..) = self.controller.read(&mut buffer) {
            self.screen.extend_from_slice(&buffer[..length]);
        }
    }
}

fn open_terminal() -> (File, File) {
    let (mut controller, mut terminal) = (-1, -1);
    // SAFETY: openpty fills in both descriptors, which are owned by nobody else, and the optional
    // arguments may be null.
    unsafe {
        let no_name = ptr::null_mut();
        assert_eq!(
            libc::openpty(&mut controller, &mut terminal, no_name, ptr::null_mut(), ptr::null_mut()),
            0
        );
        for descriptor in [controller, terminal] {
            // Other programs started by the tests must not hold the terminal open.
            assert_eq!(libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC), 0);
        }
        assert_eq!(libc::fcntl(controller, libc::F_SETFL, libc::O_NONBLOCK), 0);
        (File::from_raw_fd(controller), File::from_raw_fd(terminal))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if matches!(self.program.try_wait(), Ok(None)) {
            self.send(libc::SIGTERM);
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

/// Zombies have ended already and only wait to be collected.
pub fn is_running(process: &str) -> bool {
    let output = Command::new("ps").args(["-o", "stat=", "-p", process]).output().unwrap();
    let state = String::from_utf8(output.stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(POLL_INTERVAL);
    }
}
