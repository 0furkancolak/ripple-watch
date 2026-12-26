use std::io;
use std::os::windows::io::AsRawHandle;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode,
    SetConsoleMode,
};

/// How the console of the standard input treats what is typed.
#[derive(Clone, Copy)]
pub struct InputMode(CONSOLE_MODE);

impl InputMode {
    /// Fails if the standard input is not a console.
    pub fn current() -> io::Result<Self> {
        mode_of(io::stdin().as_raw_handle()).map(Self)
    }

    /// Delivers every key at once and does not show it. Ctrl+C and the like still work.
    pub fn with_single_keys(self) -> Self {
        Self(self.0 & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT))
    }

    pub fn apply(&self) -> io::Result<()> {
        set_mode(io::stdin().as_raw_handle(), self.0)
    }
}

/// Older console windows print the codes for colours and for clearing unless they are told not to.
pub fn allow_escape_sequences() {
    for stream in [io::stdout().as_raw_handle(), io::stderr().as_raw_handle()] {
        // Fails for files and pipes, which need nothing, and for consoles that do not know it.
        let _ = mode_of(stream).and_then(|mode| set_mode(stream, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING));
    }
}

fn mode_of(stream: HANDLE) -> io::Result<CONSOLE_MODE> {
    let mut mode = 0;
    // SAFETY: the handle is a standard stream and `mode` outlives the call.
    match unsafe { GetConsoleMode(stream, &mut mode) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(mode),
    }
}

fn set_mode(stream: HANDLE, mode: CONSOLE_MODE) -> io::Result<()> {
    // SAFETY: the standard streams of this program stay open until it ends.
    match unsafe { SetConsoleMode(stream, mode) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}
