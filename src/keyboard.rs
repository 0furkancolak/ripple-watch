//! Listens for Enter when the program is used in a terminal.
//!
//! The command has an empty stdin of its own, so nothing is taken from it.

use std::io::{self, ErrorKind, IsTerminal, Read};
use std::mem::MaybeUninit;
use std::ptr;
use std::thread;
use std::time::Duration;

/// Reading fails while a shell has put the program into the background.
const BACKGROUND_RETRY_INTERVAL: Duration = Duration::from_secs(1);

pub fn is_available() -> bool {
    io::stdin().is_terminal()
}

/// Calls `on_enter` for typed lines until it returns false.
pub fn listen(on_enter: impl Fn() -> bool + Send + 'static) {
    thread::spawn(move || {
        block_background_read_signal();
        let mut buffer = [0; 1024];
        loop {
            match io::stdin().read(&mut buffer) {
                Ok(0) => return,
                Ok(length) if !buffer[..length].contains(&b'\n') => {}
                Ok(_) if on_enter() => {}
                Ok(_) => return,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => thread::sleep(BACKGROUND_RETRY_INTERVAL),
            }
        }
    });
}

/// A background process that reads from its terminal is suspended by SIGTTIN. With the signal
/// blocked in the reading thread the read fails instead, and `bg` keeps the program running.
fn block_background_read_signal() {
    let mut signals = MaybeUninit::uninit();
    // SAFETY: sigemptyset initialises the set before it is used, and the old mask may be null.
    unsafe {
        libc::sigemptyset(signals.as_mut_ptr());
        libc::sigaddset(signals.as_mut_ptr(), libc::SIGTTIN);
        libc::pthread_sigmask(libc::SIG_BLOCK, signals.as_ptr(), ptr::null_mut());
    }
}
