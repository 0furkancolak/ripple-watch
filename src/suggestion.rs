//! Turns a path into a setting that can be pasted where the rule comes from.

use std::path::Path;

#[cfg(test)]
mod tests;

const PATTERN_CHARACTERS: &str = r"\*?[]{}";

#[derive(Clone, Copy)]
pub enum Destination {
    CommandLine,
    /// A rule in the configuration file.
    File,
}

/// For paths without a pattern of their own.
pub fn example(destination: Destination) -> &'static str {
    match destination {
        Destination::CommandLine => "-i PATTERN",
        Destination::File => "ignore = [\"PATTERN\"]",
    }
}

/// `None` if the path has no safe and exact pattern: outside of `base`, unprintable, or ending in a
/// space, which ignore files drop.
pub fn ignore_setting_for(path: &Path, base: &Path, destination: Destination) -> Option<String> {
    let relative = path.strip_prefix(base).ok()?.to_str()?;
    if relative.is_empty() || relative.ends_with(' ') || relative.chars().any(char::is_control) {
        return None;
    }
    let mut pattern = String::from("/");
    for character in relative.chars() {
        if PATTERN_CHARACTERS.contains(character) {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    match destination {
        Destination::CommandLine => Some(format!("-i '{}'", pattern.replace('\'', r"'\''"))),
        // Such a TOML string has no escapes, so it cannot hold a quote.
        Destination::File => (!pattern.contains('\'')).then(|| format!("ignore = ['{pattern}']")),
    }
}
