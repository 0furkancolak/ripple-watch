//! Decides what happens to the output of a command.

use std::io::{self, BufRead, BufReader, PipeReader, Read, Write};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use crate::label::Label;

#[cfg(test)]
mod tests;

/// Longer lines are broken up, so that output without line breaks does not fill the memory.
const MAX_LINE_BYTES: u64 = 8 * 1024;
/// Time for passing on what an ended command has written. Background processes that it left behind
/// may keep the pipe open for longer.
const DRAIN_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq)]
pub enum Style {
    /// The command writes to the terminal itself.
    Direct,
    /// The name of the rule goes in front of every line.
    Labelled(Label),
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
}

impl Style {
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

    fn pass_on_lines(
        &mut self,
        label: &Label,
        target: impl Write + io::IsTerminal + Send + 'static,
    ) -> io::Result<Stdio> {
        let (reader, writer) = io::pipe()?;
        let prefix = format!("{} | ", label.text_for(&target));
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

fn copy_lines(source: PipeReader, prefix: &str, mut target: impl Write) {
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
        let _ = target.write_all(&line);
    }
}
