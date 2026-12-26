//! Writes a first configuration file that fits the project.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use crate::config_file::DEFAULT_NAME;

const HEADER: &str = "\
# Rules for `ripple-watch run`. `ripple-watch check` looks for mistakes.
# order = \"sequential\"  # one command at a time instead of all at once
";

struct Project {
    /// Tells that the project is of this type.
    marker: &'static str,
    rule: &'static str,
}

const PROJECTS: [Project; 4] = [
    Project {
        marker: "Cargo.toml",
        rule: "name = \"cargo\"\nexts = [\"rs\", \"toml\"]\ncommand = [\"cargo\", \"test\"]\n",
    },
    Project { marker: "package.json", rule: "name = \"npm\"\ncommand = [\"npm\", \"test\"]\n" },
    Project {
        marker: "go.mod",
        rule: "name = \"go\"\nexts = [\"go\", \"mod\"]\ncommand = [\"go\", \"test\", \"./...\"]\n",
    },
    Project { marker: "Makefile", rule: "name = \"make\"\ncommand = [\"make\"]\n" },
];

#[cfg(unix)]
const FALLBACK_RULE: &str = "\
name = \"changes\"
postpone = true
command = 'echo \"$RIPPLE_WATCH_CHANGED_PATHS\"'
";
/// `set` shows the variable without running file names as code, unlike `echo %NAME%`.
#[cfg(windows)]
const FALLBACK_RULE: &str = "\
name = \"changes\"
postpone = true
command = 'set RIPPLE_WATCH_CHANGED_PATHS'
";

/// Never touches a file that exists already.
pub fn write() -> io::Result<()> {
    let mut file = File::create_new(DEFAULT_NAME)?;
    file.write_all(content_for(Path::new(".")).as_bytes())
}

fn content_for(directory: &Path) -> String {
    let mut rules: Vec<&str> = PROJECTS
        .iter()
        .filter(|project| directory.join(project.marker).exists())
        .map(|project| project.rule)
        .collect();
    if rules.is_empty() {
        rules.push(FALLBACK_RULE);
    }
    rules.iter().fold(HEADER.to_string(), |content, rule| content + "\n[[rule]]\n" + rule)
}
