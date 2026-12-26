//! Several rules from a configuration file.

mod support;

use std::time::Duration;

use support::{Fixture, is_running};

#[test]
fn every_rule_reacts_to_its_own_files() {
    let fixture = Fixture::new();
    fixture.write("src/a.rs", "");
    fixture.write("docs/a.md", "");
    fixture.write_config(
        r#"
        [[rule]]
        name = "code"
        watch = ["src"]
        exts = ["rs"]
        command = ["sh", "-c", "echo code >> $LOG"]

        [[rule]]
        name = "docs"
        watch = ["docs"]
        command = "echo docs >> $LOG"
        "#,
    );
    let _watch = fixture.watch(&["run"], &[]);
    fixture.wait_for_runs(2);

    fixture.write("docs/a.md", "new");
    fixture.wait_for_runs(3);
    fixture.write("src/a.txt", "");
    fixture.assert_no_more_runs(3);
    fixture.write("src/a.rs", "new");
    fixture.wait_for_runs(4);
    let mut first_runs = fixture.runs()[..2].to_vec();
    first_runs.sort();
    assert_eq!(first_runs, ["code", "docs"]);
    assert_eq!(fixture.runs()[2..], ["docs", "code"]);
}

#[test]
fn only_the_named_rules_run() {
    let fixture = Fixture::new();
    fixture.write_config(
        r#"
        [[rule]]
        name = "one"
        command = "echo one >> $LOG"
        [[rule]]
        name = "two"
        command = "echo two >> $LOG"
        "#,
    );
    let _watch = fixture.watch(&["run", "two"], &[]);
    fixture.wait_for_runs(1);
    fixture.assert_no_more_runs(1);
    assert_eq!(fixture.runs(), ["two"]);

    let mut unknown = fixture.watch(&["run", "three"], &[]);
    assert_eq!(unknown.wait_for_exit(), Some(2));
    unknown.wait_for_output("one, two");
}

#[test]
fn paths_are_relative_to_the_configuration_file() {
    let fixture = Fixture::new();
    fixture.write("project/src/a", "");
    fixture.write(
        "project/rules.toml",
        &fixture.config("[[rule]]\nname = \"a\"\nwatch = [\"src\"]\ncommand = \"pwd >> $LOG\"\n"),
    );
    let _watch = fixture.watch(&["run", "--config", "project/rules.toml"], &[]);
    assert!(fixture.wait_for_runs(1)[0].ends_with("/project"));
    fixture.write("project/src/a", "new");
    fixture.wait_for_runs(2);
}

#[test]
fn sequential_rules_run_one_at_a_time_and_in_order() {
    let fixture = Fixture::new();
    let rule = |name: &str| {
        format!(
            "[[rule]]\nname = \"{name}\"\ncommand = \"echo {name} start >> $LOG; sleep 0.2; echo {name} end >> $LOG\"\n"
        )
    };
    fixture.write_config(&format!(
        "order = \"sequential\"\n{}{}{}",
        rule("first"),
        rule("second"),
        rule("third")
    ));
    let _watch = fixture.watch(&["run"], &[]);
    let once = ["first start", "first end", "second start", "second end", "third start", "third end"];
    assert_eq!(fixture.wait_for_runs(6), once);

    fixture.write("a.txt", "");
    assert_eq!(fixture.wait_for_runs(12)[6..], once);
    fixture.assert_no_more_runs(12);
}

#[test]
fn a_change_during_a_sequence_starts_it_over() {
    let fixture = Fixture::new();
    fixture.write_config(
        r#"
        order = "sequential"
        [[rule]]
        name = "quick"
        command = "echo quick >> $LOG"
        [[rule]]
        name = "slow"
        command = "echo slow >> $LOG; exec sleep 60"
        "#,
    );
    let _watch = fixture.watch(&["run"], &[]);
    fixture.wait_for_runs(2);
    fixture.write("a.txt", "");
    assert_eq!(fixture.wait_for_runs(4), ["quick", "slow", "quick", "slow"]);
}

#[test]
fn parallel_output_and_status_lines_carry_the_name() {
    let fixture = Fixture::new();
    fixture.write_config(
        r#"
        [[rule]]
        name = "one"
        command = "echo out; echo err >&2; printf unfinished"
        [[rule]]
        name = "two"
        command = "sleep 60 & echo background"
        "#,
    );
    let (mut watch, stdout) = fixture.watch_with_piped_stdout(&["run"], &[]);
    watch.wait_for_output("one: command ended");
    watch.wait_for_output("two: command ended");
    watch.wait_for_output("one | err\n");
    watch.interrupt(support::SIGINT);
    let output = std::io::read_to_string(stdout).unwrap();
    let mut lines: Vec<&str> = output.lines().collect();
    lines.sort();
    assert_eq!(lines, ["one | out", "one | unfinished", "two | background"]);
}

#[test]
fn a_signal_stops_the_commands_of_all_rules() {
    let fixture = Fixture::new();
    fixture.write_config(
        r#"
        [[rule]]
        name = "one"
        command = "sleep 60 & echo $! >> $LOG; wait"
        [[rule]]
        name = "two"
        command = "sleep 60 & echo $! >> $LOG; wait"
        "#,
    );
    let mut watch = fixture.watch(&["run"], &[]);
    let processes = fixture.wait_for_runs(2);
    assert_eq!(watch.interrupt(support::SIGTERM), Some(128 + support::SIGTERM));
    assert!(processes.iter().all(|process| !is_running(process)));
}

#[test]
fn a_failing_rule_ends_the_others_as_well() {
    let fixture = Fixture::new();
    fixture.write("src/a", "");
    fixture.write_config(
        r#"
        [[rule]]
        name = "one"
        watch = ["src"]
        command = "echo $$ >> $LOG; exec sleep 60"
        [[rule]]
        name = "two"
        command = "echo $$ >> $LOG; exec sleep 60"
        "#,
    );
    let mut watch = fixture.watch(&["run"], &[]);
    let processes = fixture.wait_for_runs(2);
    std::fs::remove_dir_all(fixture.path("src")).unwrap();
    assert_eq!(watch.wait_for_exit(), Some(1));
    watch.wait_for_output("one: ");
    assert!(processes.iter().all(|process| !is_running(process)));
}

#[test]
fn rules_that_trigger_each_other_are_slowed_down() {
    let fixture = Fixture::new();
    fixture.write("a", "");
    fixture.write("b", "");
    fixture.write_config(
        r#"
        [[rule]]
        name = "ping"
        watch = ["a"]
        command = "echo run >> $LOG; date +%N > b"
        [[rule]]
        name = "pong"
        watch = ["b"]
        command = "echo run >> $LOG; date +%N > a"
        "#,
    );
    let watch = fixture.watch(&["run"], &[]);
    watch.wait_for_output("on every run");
    assert!(watch.output().contains("ignore = ['/"), "{}", watch.output());
    let runs = fixture.runs().len();
    std::thread::sleep(Duration::from_secs(2));
    assert!(fixture.runs().len() - runs <= 4, "{} runs", fixture.runs().len());
}

#[test]
fn invalid_files_are_rejected_without_showing_the_command() {
    let rule = "[[rule]]\nname = \"a\"\ncommand = \"tool --token made-up-secret\"\n";
    let cases = [
        ("", "no rules"),
        ("rule = 1", "line 1"),
        ("[[rule]]\nname = \"a\"\n", "command"),
        ("[[rule]]\nname = \"a b\"\ncommand = \"true\"\n", "name"),
        ("[[rule]]\nname = \"a\"\ncommand = []\n", "command"),
        (&format!("{rule}{rule}"), "twice"),
        (&format!("{rule}colour = 1\n"), "colour"),
        (&format!("{rule}on-busy = \"wait\"\n"), "on-busy"),
        (&format!("{rule}exts = [\"a/b\"]\n"), "exts"),
        (&format!("{rule}debounce = 999999999\n"), "debounce"),
        (&format!("{rule}watch = \"made-up-secret\"\n"), "line 4: expected"),
        ("[[rule]]\nname = \"a\"\ncommand = \"tool --token made-up-secret\n", "line 3"),
    ];
    for (content, message) in cases {
        let fixture = Fixture::new();
        fixture.write("ripple-watch.toml", content);
        let mut watch = fixture.watch(&["run"], &[]);
        assert_eq!(watch.wait_for_exit(), Some(2), "{content}");
        let output = watch.output();
        assert!(output.contains(message) && !output.contains("made-up-secret"), "{content}\n{output}");
    }

    let fixture = Fixture::new();
    let mut watch = fixture.watch(&["run"], &[]);
    assert_eq!(watch.wait_for_exit(), Some(2));
    watch.wait_for_output("ripple-watch.toml");
}

#[test]
fn a_program_called_run_is_still_reachable() {
    let fixture = Fixture::new();
    fixture.write_program("run", "echo run >> $LOG");
    let watch = fixture.watch(&["--", "run"], &[]);
    watch.wait_for_output("running run");
    let watch = fixture.watch(&["--postpone", "run"], &[]);
    watch.wait_for_output("waiting for a change");
}

#[test]
fn a_command_that_never_ends_makes_way_for_an_earlier_rule() {
    let fixture = Fixture::new();
    fixture.write("src/a", "");
    fixture.write("other/a", "");
    let rules = |on_busy: &str| {
        format!(
            r#"
            order = "sequential"
            [[rule]]
            name = "build"
            watch = ["src"]
            command = "echo build >> $LOG"
            [[rule]]
            name = "serve"
            watch = ["other"]
            on-busy = "{on_busy}"
            command = "echo serve >> $LOG; exec sleep 60"
            "#
        )
    };
    fixture.write_config(&rules("restart"));
    let watch = fixture.watch(&["run"], &[]);
    fixture.wait_for_runs(2);
    fixture.write("src/a", "new");
    assert_eq!(fixture.wait_for_runs(4), ["build", "serve", "build", "serve"]);
    fixture.assert_no_more_runs(4);
    drop(watch);

    fixture.clear_log();
    fixture.write_config(&rules("queue"));
    let _watch = fixture.watch(&["run"], &[]);
    fixture.wait_for_runs(2);
    fixture.write("src/a", "newer");
    fixture.assert_no_more_runs(2);
}

#[test]
fn a_later_rule_that_sets_an_earlier_one_off_is_slowed_down() {
    let fixture = Fixture::new();
    fixture.write("src/a", "");
    fixture.write("other/a", "");
    fixture.write_config(
        r#"
        order = "sequential"
        [[rule]]
        name = "build"
        watch = ["src"]
        command = "echo build >> $LOG"
        [[rule]]
        name = "serve"
        watch = ["other"]
        command = "date +%N > src/a; exec sleep 60"
        "#,
    );
    let watch = fixture.watch(&["run"], &[]);
    watch.wait_for_output("on every run");
    assert!(fixture.runs().len() <= 10, "{:?}", fixture.runs());
}
