//! Signals a process group and finds out whether anything in it still runs.

use std::io;

use libc::{c_int, pid_t};

#[cfg(target_os = "linux")]
mod linux;

/// Signal number 0 only checks whether the target exists.
const PROBE: c_int = 0;

pub struct ProcessGroup {
    id: pid_t,
}

impl ProcessGroup {
    /// The process id of a group's leader is also the id of the group.
    pub fn led_by(leader: u32) -> Self {
        Self { id: leader as pid_t }
    }

    pub fn signal(&self, signal: c_int) -> io::Result<()> {
        // SAFETY: killpg takes plain integers and touches no memory of this process.
        match unsafe { libc::killpg(self.id, signal) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Cheap check that also counts ended processes nobody has collected yet.
    pub fn exists(&self) -> bool {
        match self.signal(PROBE) {
            Ok(()) => true,
            Err(error) => error.raw_os_error() != Some(libc::ESRCH),
        }
    }

    /// Containers may collect orphaned zombies late or never, so they must not count as running.
    #[cfg(target_os = "linux")]
    pub fn has_running_member(&self) -> bool {
        self.exists() && linux::group_has_running_member(self.id)
    }

    /// launchd collects orphans right away, so an existing group is a running one.
    #[cfg(not(target_os = "linux"))]
    pub fn has_running_member(&self) -> bool {
        self.exists()
    }
}
