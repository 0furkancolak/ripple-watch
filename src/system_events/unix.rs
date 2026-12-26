use std::io;
use std::thread;

use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;

use super::SystemEvent;

/// Calls `on_event` until it returns false.
pub fn listen(on_event: impl Fn(SystemEvent) -> bool + Send + 'static) -> io::Result<()> {
    let mut signals = Signals::new([SIGCHLD, SIGINT, SIGQUIT, SIGTERM, SIGHUP])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            let event = match signal {
                SIGCHLD => SystemEvent::ChildEnded,
                _ => SystemEvent::EndRequested(signal as u8),
            };
            if !on_event(event) {
                return;
            }
        }
    });
    Ok(())
}
