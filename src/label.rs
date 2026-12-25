//! The name of a rule as it appears in front of its lines.

use std::io::IsTerminal;

/// ANSI codes for cyan, yellow, magenta, green and blue. Red is left to errors.
const COLORS: [u8; 5] = [36, 33, 35, 32, 34];

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    name: String,
    color: u8,
}

impl Label {
    /// Neighbouring rules get different colours.
    pub fn new(name: &str, index: usize) -> Self {
        Self { name: name.to_string(), color: COLORS[index % COLORS.len()] }
    }

    /// Coloured if `stream` is a terminal and the user did not opt out.
    pub fn text_for(&self, stream: &impl IsTerminal) -> String {
        let is_colored =
            stream.is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
        if is_colored { format!("\x1b[{}m{}\x1b[0m", self.color, self.name) } else { self.name.clone() }
    }
}
