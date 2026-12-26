//! A job object holds everything that the command starts, even after the command itself has ended.

use std::io;
use std::process::{Child, Command};

use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

use super::job::Job;
use crate::signal::Signal;

pub struct ProcessGroup {
    job: Job,
    /// Its process id is also the number of the console's process group.
    leader: u32,
}

impl ProcessGroup {
    /// The process group keeps a Ctrl+C in the console away from the command and lets Ctrl+Break
    /// reach the command alone.
    pub fn start(command: &mut Command) -> io::Result<(Child, Self)> {
        let (job, leader) = Job::spawn(command, CREATE_NEW_PROCESS_GROUP)?;
        let group = Self { job, leader: leader.id() };
        Ok((leader, group))
    }

    pub fn signal(&self, signal: Signal) -> io::Result<()> {
        if signal == Signal::KILL {
            return self.job.kill();
        }
        // SAFETY: the call takes plain integers. The number of the group is still taken, because
        // the handle of the leader is open as long as this group is in use.
        match unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, self.leader) } {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }

    /// Ctrl+Break always reaches the whole group.
    pub fn signal_leader(&self, _signal: Signal) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "Windows cannot signal a single program"))
    }

    /// If nothing can be found out, the safe answer is that something still runs.
    pub fn exists(&self) -> bool {
        !self.job.is_empty().unwrap_or(false)
    }

    pub fn has_running_member(&self) -> bool {
        self.exists()
    }
}
