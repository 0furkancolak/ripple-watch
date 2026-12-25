use std::time::Duration;

use super::*;
use crate::rule::{ChangeKind, OnBusy};

#[test]
fn every_key_reaches_the_rule() {
    let plan = parse(
        r#"
        order = "sequential"
        [[rule]]
        name = "build"
        watch = ["src", "Cargo.toml"]
        ignore = ["*.log"]
        exts = [".rs", "toml"]
        events = ["create", "change"]
        default-ignores = false
        wait-for-removed = true
        poll = 1000
        on-busy = "queue"
        postpone = true
        debounce = 20
        grace = 30
        signal = "INT"
        timeout = 40
        quiet = true
        notify = true
        on-success = "echo ok"
        on-failure = ["echo", "failed"]
        clear = true
        placeholders = false
        command = ["cargo", "build"]
        "#,
    )
    .unwrap();
    let expected = Rule {
        name: Some("build".into()),
        paths: vec!["src".into(), "Cargo.toml".into()],
        ignore_patterns: vec!["*.log".into()],
        extensions: vec!["rs".into(), "toml".into()],
        change_kinds: vec![ChangeKind::Create, ChangeKind::Change],
        default_ignores: DefaultIgnores::Disabled,
        wait_for_removed: true,
        poll: Some(Duration::from_secs(1)),
        on_busy: OnBusy::Queue,
        postpone: true,
        debounce: Duration::from_millis(20),
        grace: Duration::from_millis(30),
        stop_signal: Signal::parse("INT").unwrap(),
        reload_signal: None,
        timeout: Some(Duration::from_millis(40)),
        clear: true,
        placeholders: Placeholders::Disabled,
        quiet: true,
        notify: true,
        on_success: Some(CommandLine::shell("echo ok")),
        on_failure: Some(CommandLine { program: "echo".into(), arguments: vec!["failed".into()] }),
        command: CommandLine { program: "cargo".into(), arguments: vec!["build".into()] },
    };
    assert_eq!(plan, Plan { rules: vec![expected], order: Order::Sequential, options: Options::default() });
}

#[test]
fn a_string_is_a_shell_command() {
    let plan = parse("[[rule]]\nname = \"a\"\ncommand = \"a && b\"\n").unwrap();
    assert_eq!(plan.rules[0].command, CommandLine::shell("a && b"));
    assert_eq!(plan.rules[0].paths, [PathBuf::from(".")]);
    assert_eq!(plan.order, Order::Parallel);
}

#[test]
fn large_input_is_rejected() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), "#".repeat(MAX_BYTES as usize + 1)).unwrap();
    assert!(load(file.path(), &[]).unwrap_err().contains("larger"));
    let rules: String =
        (0..=MAX_RULES).map(|index| format!("[[rule]]\nname = \"r{index}\"\ncommand = \"true\"\n")).collect();
    assert!(parse(&rules).unwrap_err().contains("more than"));
}
