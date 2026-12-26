use std::io::{self, ErrorKind, Read};
use std::thread;

use super::Key;
use crate::terminal::InputMode;

/// Gives the console back when dropped.
pub struct Keyboard {
    original: InputMode,
}

/// Calls `on_key` until it returns false. Returns `None` without a console.
pub fn listen(on_key: impl Fn(Key) -> bool + Send + 'static) -> io::Result<Option<Keyboard>> {
    // The window of Git Bash calls itself a terminal too, but it is a pipe and hands over whole lines.
    let Ok(original) = InputMode::current() else {
        return Ok(None);
    };
    original.with_single_keys().apply()?;
    thread::spawn(move || {
        loop {
            match read_keys() {
                Ok(keys) if keys.iter().all(|key| on_key(*key)) => {}
                // Half of a character that does not fit into one unit, which is no key of ours.
                Err(error) if error.kind() == ErrorKind::InvalidData => {}
                Ok(_) | Err(_) => return,
            }
        }
    });
    Ok(Some(Keyboard { original }))
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        let _ = self.original.apply();
    }
}

/// Nothing is read after Ctrl+Z, which does not end the input of a console.
fn read_keys() -> io::Result<Vec<Key>> {
    let mut buffer = [0; 64];
    let length = io::stdin().read(&mut buffer)?;
    Ok(buffer[..length].iter().filter_map(|byte| Key::from_byte(*byte)).collect())
}
