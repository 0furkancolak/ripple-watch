//! Runs the command in its own process group, so that everything it starts can be stopped with it.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::changed_paths::Variable;
use crate::output::Sinks;
use crate::rule::CommandLine;
use crate::signal::Signal;
use group::ProcessGroup;

mod group;
#[cfg(test)]
mod tests;

const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// How long the kernel gets to remove processes after SIGKILL.
const KILL_TIMEOUT: Duration = Duration::from_secs(1);

pub struct Run {
    leader: Child,
    group: ProcessGroup,
    leader_state: LeaderState,
    group_state: GroupState,
}

#[derive(PartialEq)]
enum LeaderState {
    Running,
    Exited,
}

/// The group outlives its leader when the command leaves background processes behind.
#[derive(PartialEq)]
enum GroupState {
    Present,
    /// The group id may belong to someone else by now and must not be signalled again.
    Released,
}

#[derive(Debug, PartialEq)]
pub enum StopOutcome {
    Terminated,
    Killed,
    Survived,
}

impl Run {
    pub fn start(command_line: &CommandLine, environment: &[Variable], sinks: Sinks) -> io::Result<Self> {
        let mut command = Command::new(&command_line.program);
        for (name, value) in environment {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        let leader = command
            .args(&command_line.arguments)
            // A background process group is suspended when it reads from the terminal.
            .stdin(Stdio::null())
            .stdout(sinks.stdout)
            .stderr(sinks.stderr)
            .process_group(0)
            .spawn()?;
        Ok(Self {
            group: ProcessGroup::led_by(leader.id()),
            leader,
            leader_state: LeaderState::Running,
            group_state: GroupState::Present,
        })
    }

    /// Returns the command's exit status once, when it has ended.
    pub fn take_exit_status(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.leader_state == LeaderState::Exited {
            return Ok(None);
        }
        let result = self.leader.try_wait();
        if !matches!(result, Ok(None)) {
            self.leader_state = LeaderState::Exited;
        }
        result
    }

    /// True once neither the command nor anything in its process group is left.
    pub fn is_gone(&mut self) -> bool {
        if self.group_state == GroupState::Released {
            return true;
        }
        // An exited leader stays in the group as a zombie until its status is collected.
        let _ = self.take_exit_status();
        if self.leader_state == LeaderState::Exited && !self.group.exists() {
            self.group_state = GroupState::Released;
        }
        self.group_state == GroupState::Released
    }

    /// Leaves the rest of the group alone.
    pub fn signal_leader(&mut self, signal: Signal) -> io::Result<()> {
        if self.leader_state == LeaderState::Exited {
            return Ok(());
        }
        // SAFETY: kill takes plain integers. The id is still taken, because the status of the
        // leader has not been collected yet.
        match unsafe { libc::kill(self.leader.id() as libc::pid_t, signal.number) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub fn stop(mut self, signal: Signal, grace: Duration) -> StopOutcome {
        if self.is_gone() {
            return StopOutcome::Terminated;
        }
        // Failures need no handling here: a group that is still present gets reported as such.
        let _ = self.group.signal(signal.number);
        if self.wait_until_gone(grace) {
            return StopOutcome::Terminated;
        }
        self.kill()
    }

    fn kill(&mut self) -> StopOutcome {
        let _ = self.group.signal(libc::SIGKILL);
        if self.wait_until_gone(KILL_TIMEOUT) {
            return StopOutcome::Killed;
        }
        self.group_state = GroupState::Released;
        StopOutcome::Survived
    }

    /// Stricter than `is_gone` and costlier, so it is only used while stopping.
    fn has_ended(&mut self) -> bool {
        if !self.is_gone() && self.leader_state == LeaderState::Exited && !self.group.has_running_member() {
            self.group_state = GroupState::Released;
        }
        self.group_state == GroupState::Released
    }

    fn wait_until_gone(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while !self.has_ended() {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(POLL_INTERVAL);
        }
        true
    }
}

impl Drop for Run {
    /// Covers panics, the normal path is `stop`.
    fn drop(&mut self) {
        if !self.is_gone() {
            self.kill();
        }
    }
}
