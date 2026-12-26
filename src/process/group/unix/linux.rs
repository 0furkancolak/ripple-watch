//! Tells running processes from zombies with the help of /proc.

use std::fs;

use libc::pid_t;

#[cfg(test)]
mod tests;

/// Positions in /proc/PID/stat, counted from the state that follows the command name.
const STATE: usize = 0;
const GROUP: usize = 2;
const THREAD_COUNT: usize = 17;

struct ProcessStat {
    state: String,
    group: pid_t,
    thread_count: u32,
}

pub fn group_has_running_member(group: pid_t) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        // Without /proc the safe answer is that the group still runs.
        return true;
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().as_encoded_bytes()[0].is_ascii_digit())
        // A process may end while the directory is being read.
        .filter_map(|entry| fs::read(entry.path().join("stat")).ok())
        .filter_map(|stat| ProcessStat::parse(&String::from_utf8_lossy(&stat)))
        .any(|process| process.group == group && process.is_running())
}

impl ProcessStat {
    fn parse(stat: &str) -> Option<Self> {
        // The command name may itself contain spaces and parentheses.
        let (_, after_name) = stat.rsplit_once(')')?;
        let fields: Vec<&str> = after_name.split_whitespace().collect();
        Some(Self {
            state: fields.get(STATE)?.to_string(),
            group: fields.get(GROUP)?.parse().ok()?,
            thread_count: fields.get(THREAD_COUNT)?.parse().ok()?,
        })
    }

    /// A process whose main thread ended looks like a zombie while its other threads go on.
    fn is_running(&self) -> bool {
        let has_ended = matches!(self.state.as_str(), "Z" | "X");
        !has_ended || self.thread_count > 1
    }
}
