//! Signals, terminals and permissions.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr;

pub use libc::{SIGINT, SIGTERM};

use super::{Fixture, Watch, wait_until};

/// Everything that asks the program to end, with the exit code that follows.
pub const END_SIGNALS: [(i32, i32); 4] =
    [(libc::SIGINT, 130), (libc::SIGTERM, 143), (libc::SIGHUP, 129), (libc::SIGQUIT, 131)];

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

    /// A program that runs `script`.
    pub fn write_program(&self, name: &str, script: &str) {
        self.write_executable(name, &format!("#!/bin/sh\n{}\n", self.script(script)));
    }

    /// Runs the program with a terminal as stdin and stdout.
    pub fn watch_in_terminal(&self, options: &[&str], command: &[&str]) -> Terminal {
        let (controller, terminal) = open_terminal();
        let stdin = terminal.try_clone().unwrap();
        let user_side = terminal.try_clone().unwrap();
        let watch = self.start(options, command, stdin.into(), terminal.into());
        Terminal { watch, controller, user_side, screen: Vec::new() }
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

pub fn resolve(path: &Path) -> PathBuf {
    path.canonicalize().unwrap()
}

pub fn adapt_options(options: &[&str]) -> Vec<OsString> {
    options.iter().map(OsString::from).collect()
}

pub fn adapt_config(text: &str) -> String {
    text.to_string()
}

pub fn adapt_script(text: &str) -> String {
    text.to_string()
}

pub fn adapt_hook(script: &str) -> String {
    script.to_string()
}

pub fn prepare_for_signals(_program: &mut Command) {}

pub fn send_signal(program: &Child, signal: i32) {
    // SAFETY: kill takes plain integers and the child has not been waited for yet.
    unsafe { libc::kill(program.id() as i32, signal) };
}

/// Zombies have ended already and only wait to be collected.
pub fn is_running(process: &str) -> bool {
    let output = Command::new("ps").args(["-o", "stat=", "-p", process]).output().unwrap();
    let state = String::from_utf8(output.stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}
