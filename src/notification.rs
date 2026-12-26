//! Desktop notifications, shown by a program that comes with the system.

use std::process::Stdio;
use std::thread;
use std::{io, process::Child};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as system;

#[cfg(all(unix, not(target_os = "macos")))]
mod freedesktop;
#[cfg(all(unix, not(target_os = "macos")))]
use freedesktop as system;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

pub fn show(title: &str, text: &str) -> io::Result<()> {
    let child = system::command(title, text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", system::PROGRAM)))?;
    collect_status(child);
    Ok(())
}

/// The next run must not wait for the desktop.
fn collect_status(mut child: Child) {
    thread::spawn(move || child.wait());
}
