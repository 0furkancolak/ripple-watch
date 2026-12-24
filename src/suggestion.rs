//! Turns a path into an `-i` argument that can be pasted into a shell.

use std::path::Path;

#[cfg(test)]
mod tests;

const PATTERN_CHARACTERS: &str = r"\*?[]{}";

/// `None` if the path has no safe and exact pattern: outside of `base`, unprintable, or ending in a
/// space, which ignore files drop.
pub fn ignore_argument_for(path: &Path, base: &Path) -> Option<String> {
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
    Some(format!("-i '{}'", pattern.replace('\'', r"'\''")))
}
