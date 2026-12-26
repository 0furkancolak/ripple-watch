//! Decides what happens to the output of a command.

use std::borrow::Cow;
use std::io::{self, BufRead, BufReader, IsTerminal, PipeReader, Read, Write};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::label::Label;
use crate::report;

#[cfg(test)]
mod tests;

/// Longer lines are broken up, so that output without line breaks does not fill the memory.
const MAX_LINE_BYTES: u64 = 8 * 1024;
const MAX_HELD_BYTES: usize = 1024 * 1024;
/// Time for passing on what an ended command has written. Background processes that it left behind
/// may keep the pipe open for longer.
const DRAIN_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq)]
pub enum Style {
    /// The command writes to the terminal itself.
    Direct,
    /// The name of the rule goes in front of every line.
    Labelled(Label),
    /// Kept back until it is known whether the command fails.
    Held(Option<Label>),
}

/// The two ends that a command writes to.
pub struct Sinks {
    pub stdout: Stdio,
    pub stderr: Stdio,
}

/// The threads that pass the output of one command on.
#[derive(Default)]
pub struct Capture {
    /// Each one is disconnected when its thread ends.
    readers: Vec<Receiver<()>>,
    held: Option<Held>,
}

struct Held {
    output: Arc<Mutex<Tail>>,
    label: Option<Label>,
}

/// The end of a long output, which usually tells what went wrong.
#[derive(Default)]
struct Tail {
    bytes: Vec<u8>,
    is_truncated: bool,
}

impl Style {
    pub fn hold(self) -> Self {
        match self {
            Self::Direct => Self::Held(None),
            Self::Labelled(label) => Self::Held(Some(label)),
            Self::Held(_) => self,
        }
    }

    pub fn open(&self) -> io::Result<(Sinks, Capture)> {
        match self {
            Self::Direct => {
                Ok((Sinks { stdout: Stdio::inherit(), stderr: Stdio::inherit() }, Capture::default()))
            }
            Self::Labelled(label) => {
                let mut capture = Capture::default();
                let stdout = capture.pass_on_lines(label, io::stdout())?;
                let stderr = capture.pass_on_lines(label, io::stderr())?;
                Ok((Sinks { stdout, stderr }, capture))
            }
            Self::Held(label) => {
                let mut capture = Capture::default();
                // A single pipe keeps both streams in order.
                let (reader, writer) = io::pipe()?;
                let sinks = Sinks { stdout: writer.try_clone()?.into(), stderr: writer.into() };
                let output = Arc::new(Mutex::new(Tail::default()));
                let target = output.clone();
                capture.read_in_background(move || collect(reader, &target));
                capture.held = Some(Held { output, label: label.clone() });
                Ok((sinks, capture))
            }
        }
    }
}

impl Capture {
    /// Waits until everything written so far has been passed on.
    pub fn drain(&self) {
        for reader in &self.readers {
            if let Err(RecvTimeoutError::Timeout) = reader.recv_timeout(DRAIN_TIMEOUT) {
                return;
            }
        }
    }

    /// Shows what was held back, if anything.
    pub fn release(&self) {
        let Some(held) = &self.held else {
            return;
        };
        let tail = std::mem::take(&mut *lock(&held.output));
        if tail.is_truncated {
            report::info("the output is long, this is the end of it");
        }
        let stderr = io::stderr();
        match &held.label {
            Some(label) => copy_lines(tail.bytes.as_slice(), &prefix_of(label, &stderr), stderr),
            None => {
                let _ = stderr.lock().write_all(&printable(&tail.bytes, &stderr));
            }
        }
    }

    fn pass_on_lines(
        &mut self,
        label: &Label,
        target: impl Write + IsTerminal + Send + 'static,
    ) -> io::Result<Stdio> {
        let (reader, writer) = io::pipe()?;
        let prefix = prefix_of(label, &target);
        self.read_in_background(move || copy_lines(reader, &prefix, target));
        Ok(writer.into())
    }

    fn read_in_background(&mut self, read: impl FnOnce() + Send + 'static) {
        let (end, reader) = mpsc::channel();
        thread::spawn(move || {
            read();
            drop(end);
        });
        self.readers.push(reader);
    }
}

impl Tail {
    fn add(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        // Cutting rarely keeps this fast.
        if self.bytes.len() > 2 * MAX_HELD_BYTES {
            self.bytes.drain(..self.bytes.len() - MAX_HELD_BYTES);
            self.is_truncated = true;
        }
    }
}

fn lock(output: &Mutex<Tail>) -> MutexGuard<'_, Tail> {
    output.lock().unwrap_or_else(PoisonError::into_inner)
}

fn collect(mut source: PipeReader, target: &Mutex<Tail>) {
    let mut buffer = [0; 8 * 1024];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => return,
            Ok(length) => lock(target).add(&buffer[..length]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

fn prefix_of(label: &Label, target: &impl IsTerminal) -> String {
    format!("{} | ", label.text_for(target))
}

#[cfg(unix)]
fn printable<'a>(bytes: &'a [u8], _target: &impl IsTerminal) -> Cow<'a, [u8]> {
    bytes.into()
}

/// A Windows console refuses everything that is not UTF-8, which many programs still write there.
#[cfg(windows)]
fn printable<'a>(bytes: &'a [u8], target: &impl IsTerminal) -> Cow<'a, [u8]> {
    if !target.is_terminal() {
        return bytes.into();
    }
    match String::from_utf8_lossy(bytes) {
        Cow::Borrowed(text) => text.as_bytes().into(),
        Cow::Owned(text) => text.into_bytes().into(),
    }
}

fn copy_lines(source: impl Read, prefix: &str, mut target: impl Write + IsTerminal) {
    let mut source = BufReader::new(source);
    loop {
        let mut line = prefix.as_bytes().to_vec();
        match source.by_ref().take(MAX_LINE_BYTES).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if !line.ends_with(b"\n") {
            line.push(b'\n');
        }
        // Goes on when the reader is gone, because the command must not block on a full pipe.
        let _ = target.write_all(&printable(&line, &target));
    }
}
