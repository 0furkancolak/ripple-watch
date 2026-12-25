//! Writes JSON objects. Reading is not needed, so a library would be too much.

use std::fmt::Write;

#[cfg(test)]
mod tests;

pub struct Object {
    text: String,
}

impl Object {
    pub fn new() -> Self {
        Self { text: "{".into() }
    }

    pub fn text(mut self, key: &str, value: &str) -> Self {
        self.add_key(key);
        write_string(&mut self.text, value);
        self
    }

    pub fn number(mut self, key: &str, value: i64) -> Self {
        self.add_key(key);
        self.text += &value.to_string();
        self
    }

    pub fn flag(mut self, key: &str, value: bool) -> Self {
        self.add_key(key);
        self.text += if value { "true" } else { "false" };
        self
    }

    pub fn list(mut self, key: &str, values: impl IntoIterator<Item = String>) -> Self {
        self.add_key(key);
        self.text.push('[');
        for (index, value) in values.into_iter().enumerate() {
            if index > 0 {
                self.text.push(',');
            }
            write_string(&mut self.text, &value);
        }
        self.text.push(']');
        self
    }

    pub fn finish(mut self) -> String {
        self.text.push('}');
        self.text
    }

    fn add_key(&mut self, key: &str) {
        if self.text.len() > 1 {
            self.text.push(',');
        }
        write_string(&mut self.text, key);
        self.text.push(':');
    }
}

fn write_string(target: &mut String, value: &str) {
    target.push('"');
    for character in value.chars() {
        match character {
            '"' | '\\' => {
                target.push('\\');
                target.push(character);
            }
            control if control < ' ' => {
                let _ = write!(target, "\\u{:04x}", u32::from(control));
            }
            other => target.push(other),
        }
    }
    target.push('"');
}
