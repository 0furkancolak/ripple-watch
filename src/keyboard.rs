//! Listens for single keys when the program is used in a terminal.
//!
//! The command has an empty stdin of its own, so nothing is taken from it.

use std::io::{self, ErrorKind, IsTerminal, Read};
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use signal_hook::consts::SIGTSTP;
use signal_hook::iterator::Signals;
use signal_hook::low_level;

use crate::terminal::{self, InputMode};

/// Shells set the terminal up anew when they bring the program back, so this has to be repeated.
const MODE_CHECK_INTERVAL: Duration = Duration::from_millis(500);

pub const HELP: &str = "\
keys:
  Enter  run again
  p      pause, and go on
  s      show the latest runs
  c      clear the terminal
  q      quit
  h      show this help";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    RunNow,
    TogglePause,
    ShowSummary,
    Clear,
    Quit,
    ShowHelp,
}

/// Gives the terminal back when dropped.
pub struct Keyboard {
    claim: Arc<Mutex<Claim>>,
}

struct Claim {
    original: InputMode,
    state: ClaimState,
}

#[derive(PartialEq)]
enum ClaimState {
    Wanted,
    /// The terminal belongs to others while the program is suspended or ending.
    Released,
}

/// Calls `on_key` until it returns false. Returns `None` without a terminal.
pub fn listen(on_key: impl Fn(Key) -> bool + Send + 'static) -> io::Result<Option<Keyboard>> {
    if !io::stdin().is_terminal() {
        return Ok(None);
    }
    let claim = Arc::new(Mutex::new(Claim { original: InputMode::current()?, state: ClaimState::Wanted }));
    release_while_suspended(claim.clone())?;
    let keyboard = Keyboard { claim: claim.clone() };
    thread::spawn(move || {
        block_background_signals();
        loop {
            if !terminal::is_in_foreground() {
                thread::sleep(MODE_CHECK_INTERVAL);
                continue;
            }
            lock(&claim).take();
            match read_keys() {
                Ok(keys) if keys.iter().all(|key| on_key(*key)) => {}
                Ok(_) => return,
                // The program has just been put into the background.
                Err(_) => thread::sleep(MODE_CHECK_INTERVAL),
            }
        }
    });
    Ok(Some(keyboard))
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        lock(&self.claim).release();
    }
}

impl Claim {
    fn take(&mut self) {
        if self.state == ClaimState::Released {
            return;
        }
        // Keys that need Enter to be seen are still better than none.
        if let Ok(mode) = InputMode::current()
            && !mode.has_single_keys()
        {
            let _ = mode.with_single_keys().apply();
        }
    }

    fn release(&mut self) {
        self.state = ClaimState::Released;
        if terminal::is_in_foreground() {
            let _ = self.original.apply();
        }
    }
}

fn lock(claim: &Mutex<Claim>) -> MutexGuard<'_, Claim> {
    claim.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Leaves the terminal in order for the shell after Ctrl-Z.
fn release_while_suspended(claim: Arc<Mutex<Claim>>) -> io::Result<()> {
    let mut signals = Signals::new([SIGTSTP])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            lock(&claim).release();
            // Returns when the program goes on.
            let _ = low_level::emulate_default_handler(signal);
            lock(&claim).state = ClaimState::Wanted;
        }
    });
    Ok(())
}

/// Waits for a while only, so that the mode gets checked now and then.
fn read_keys() -> io::Result<Vec<Key>> {
    let mut request = libc::pollfd { fd: libc::STDIN_FILENO, events: libc::POLLIN, revents: 0 };
    let timeout = MODE_CHECK_INTERVAL.as_millis() as libc::c_int;
    // SAFETY: the pointer is valid for the one element that is announced.
    match unsafe { libc::poll(&mut request, 1, timeout) } {
        0 => return Ok(Vec::new()),
        1.. => {}
        _ => return ignore_interruption(io::Error::last_os_error()),
    }
    let mut buffer = [0; 64];
    match io::stdin().read(&mut buffer) {
        // The terminal is gone, which SIGHUP reports as well.
        Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
        Ok(length) => Ok(buffer[..length].iter().filter_map(|byte| Key::from_byte(*byte)).collect()),
        Err(error) => ignore_interruption(error),
    }
}

fn ignore_interruption(error: io::Error) -> io::Result<Vec<Key>> {
    if error.kind() == ErrorKind::Interrupted { Ok(Vec::new()) } else { Err(error) }
}

impl Key {
    fn from_byte(byte: u8) -> Option<Self> {
        match byte.to_ascii_lowercase() {
            b'\n' | b'\r' => Some(Self::RunNow),
            b'p' => Some(Self::TogglePause),
            b's' => Some(Self::ShowSummary),
            b'c' => Some(Self::Clear),
            b'q' => Some(Self::Quit),
            b'h' | b'?' => Some(Self::ShowHelp),
            _ => None,
        }
    }
}

/// A background process that uses its terminal is suspended by these signals. With the signals
/// blocked in this thread, reading fails instead and `bg` keeps the program running.
fn block_background_signals() {
    let mut signals = MaybeUninit::uninit();
    // SAFETY: sigemptyset initialises the set before it is used, and the old mask may be null.
    unsafe {
        libc::sigemptyset(signals.as_mut_ptr());
        libc::sigaddset(signals.as_mut_ptr(), libc::SIGTTIN);
        libc::sigaddset(signals.as_mut_ptr(), libc::SIGTTOU);
        libc::pthread_sigmask(libc::SIG_BLOCK, signals.as_ptr(), ptr::null_mut());
    }
}
