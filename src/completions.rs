//! Writes completion scripts for shells.
//!
//! Without an answer of their own, the scripts leave the word to the shell, which completes files.

use std::fmt::Write;

use crate::options::{OPTIONS, OptionSpec, Value};

pub const SHELL_NAMES: [&str; 3] = ["bash", "zsh", "fish"];

pub const SUBCOMMANDS: [(&str, &str); 4] = [
    ("run", "Run the rules of a file"),
    ("init", "Write a first file with rules"),
    ("check", "Check the file with rules"),
    ("completions", "Print a completion script"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "bash" => Ok(Self::Bash),
            "zsh" => Ok(Self::Zsh),
            "fish" => Ok(Self::Fish),
            other => Err(format!("{other:?} is not one of {}", SHELL_NAMES.join(", "))),
        }
    }
}

pub fn script_for(shell: Shell) -> String {
    match shell {
        Shell::Bash => bash(),
        Shell::Zsh => zsh(),
        Shell::Fish => fish(),
    }
}

fn names_of(option: &OptionSpec) -> impl Iterator<Item = &'static str> {
    option.short.into_iter().chain([option.long])
}

fn names_where(accept: impl Fn(&OptionSpec) -> bool, separator: &str) -> String {
    let names: Vec<&str> = OPTIONS.iter().filter(|option| accept(option)).flat_map(names_of).collect();
    names.join(separator)
}

fn bash() -> String {
    let with_value = names_where(|option| option.value != Value::None, "|");
    let without_answer = names_where(|option| matches!(option.value, Value::Path | Value::Text), "|");
    let all = names_where(|_| true, " ");
    let subcommands = SUBCOMMANDS.map(|(name, _)| name).join(" ");
    let mut choices = String::new();
    for option in &OPTIONS {
        if let Value::OneOf(values) = option.value {
            let _ = writeln!(choices, "    {}) words=\"{}\" ;;", option.long, values.join(" "));
        }
    }
    // Works with the old bash 3.2 of macOS.
    format!(
        r#"_ripple_watch() {{
  local current="${{COMP_WORDS[COMP_CWORD]}}" previous="${{COMP_WORDS[COMP_CWORD-1]}}"
  local index=1 subcommand="" words=""
  COMPREPLY=()
  while [ "$index" -lt "$COMP_CWORD" ]; do
    case "${{COMP_WORDS[index]}}" in
      --) return ;;
      {with_value}) index=$((index + 1)) ;;
      -*) ;;
      *)
        if [ "$index" -eq 1 ]; then
          case " {subcommands} " in
            *" ${{COMP_WORDS[1]}} "*) subcommand="${{COMP_WORDS[1]}}" ;;
          esac
        fi
        # Everything after a command belongs to that command.
        [ -n "$subcommand" ] || return
        ;;
    esac
    index=$((index + 1))
  done
  case "$previous" in
    {without_answer}) return ;;
{choices}    completions) [ "$COMP_CWORD" -eq 2 ] && words="{shells}" ;;
  esac
  if [ -z "$words" ]; then
    case "$current" in
      -*) words="{all}" ;;
      *)
        [ "$COMP_CWORD" -eq 1 ] || return
        words="{subcommands} $(compgen -c -- "$current")"
        ;;
    esac
  fi
  COMPREPLY=($(compgen -W "$words" -- "$current"))
}}
complete -o default -F _ripple_watch ripple-watch"#,
        shells = SHELL_NAMES.join(" ")
    )
}

fn zsh() -> String {
    let mut options = String::new();
    for option in &OPTIONS {
        let help = option.help;
        let value = match option.value {
            Value::None => String::new(),
            Value::Path => ":path:_files".into(),
            Value::Text => ":value:".into(),
            Value::OneOf(values) => format!(":value:({})", values.join(" ")),
        };
        let _ = match option.short {
            Some(short) => {
                writeln!(options, "    '*'{{{short},{}}}'[{help}]{value}' \\", option.long)
            }
            None => writeln!(options, "    '*{}[{help}]{value}' \\", option.long),
        };
    }
    let subcommands = SUBCOMMANDS.map(|(name, help)| format!("'{name}:{help}'")).join(" ");
    format!(
        r#"#compdef ripple-watch
_ripple_watch_first() {{
  local -a subcommands=({subcommands})
  _describe -t subcommands subcommand subcommands
  _command_names -e
}}
_ripple_watch() {{
  local -a options=(
{options}  )
  case ${{words[2]}} in
    completions) _values shell {shells}; return ;;
    run|init|check) shift words; (( CURRENT-- )); _arguments -s $options '*:name:'; return ;;
  esac
  _arguments -s -S $options '(-)1:command:_ripple_watch_first' '*::arguments:_normal'
}}
if [ "$funcstack[1]" = "_ripple-watch" ]; then
  _ripple_watch "$@"
else
  compdef _ripple_watch ripple-watch
fi"#,
        options = options.replace(" \\\n", "\n"),
        shells = SHELL_NAMES.join(" ")
    )
}

fn fish() -> String {
    let mut script = String::new();
    let first = "__fish_is_nth_token 1";
    for (name, help) in SUBCOMMANDS {
        let _ = writeln!(script, "complete -c ripple-watch -n '{first}' -a {name} -d '{help}'");
    }
    let subcommands = SUBCOMMANDS.map(|(name, _)| name).join(" ");
    let _ = writeln!(
        script,
        "complete -c ripple-watch -n 'not __fish_seen_subcommand_from {subcommands}' \
         -a '(__fish_complete_subcommand)'"
    );
    let _ = writeln!(
        script,
        "complete -c ripple-watch -n '__fish_seen_subcommand_from completions' -xa '{}'",
        SHELL_NAMES.join(" ")
    );
    for option in &OPTIONS {
        let short = option.short.map(|short| format!(" -s {}", short.trim_start_matches('-')));
        let value = match option.value {
            Value::None => String::new(),
            Value::Path => " -rF".into(),
            Value::Text => " -x".into(),
            Value::OneOf(values) => format!(" -xa '{}'", values.join(" ")),
        };
        let _ = writeln!(
            script,
            "complete -c ripple-watch -l {}{}{value} -d '{}'",
            option.long.trim_start_matches('-'),
            short.unwrap_or_default(),
            option.help
        );
    }
    script.trim_end().to_string()
}
