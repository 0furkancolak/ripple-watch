use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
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

    /// Fills in the path of the log.
    pub fn script(&self, text: &str) -> String {
        text.replace("$LOG", self.log().to_str().unwrap())
    }

    pub fn clear_log(&self) {
        fs::write(self.log(), "").unwrap();
    }

    pub fn watch(&self, options: &[&str], command: &[&str]) -> Watch {
        let output = self.outside.path().join("output");
        let program = Command::new(env!("CARGO_BIN_EXE_ripple-watch"))
            .args(options)
            .args(command)
            .current_dir(self.watched.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(&output).unwrap())
            .spawn()
            .unwrap();
        Watch { program, output }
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
