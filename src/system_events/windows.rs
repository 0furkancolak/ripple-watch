use std::io;
use std::sync::{Mutex, PoisonError};
use std::thread;

use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::core::BOOL;

use super::SystemEvent;

/// The numbers that the C library of Windows gives to these events.
const SIGINT: u8 = 2;
const SIGBREAK: u8 = 21;
const HANDLED: BOOL = 1;

type Listener = Box<dyn Fn(SystemEvent) -> bool + Send>;

static LISTENER: Mutex<Option<Listener>> = Mutex::new(None);

/// Calls `on_event` until it returns false.
pub fn listen(on_event: impl Fn(SystemEvent) -> bool + Send + 'static) -> io::Result<()> {
    *LISTENER.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(on_event));
    // SAFETY: the handler is a function that lives as long as the program.
    match unsafe { SetConsoleCtrlHandler(Some(handle), 1) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Windows calls this on a thread of its own.
unsafe extern "system" fn handle(event: u32) -> BOOL {
    let signal = if event == CTRL_C_EVENT { SIGINT } else { SIGBREAK };
    let mut listener = LISTENER.lock().unwrap_or_else(PoisonError::into_inner);
    if listener.as_ref().is_some_and(|on_event| !on_event(SystemEvent::EndRequested(signal))) {
        *listener = None;
    }
    drop(listener);
    if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        wait_for_end_of_program();
    }
    HANDLED
}

/// After a closed window or a logoff Windows ends the program as soon as the handler returns, and
/// after a few seconds anyway. Until then the commands get the chance to end properly.
fn wait_for_end_of_program() -> ! {
    loop {
        thread::park();
    }
}
