//! Configuration helpers, the event log and shell completion.

mod support;

use std::fs;
use std::process::Command;

use support::Fixture;

const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };
/// Windows has a `bash` of its own, which only starts Linux.
const BASH: &str = if cfg!(windows) { r"C:\Program Files\Git\bin\bash.exe" } else { "bash" };

#[test]
fn init_writes_a_file_that_works_and_never_overwrites() {
    let fixture = Fixture::new();
    fixture.write("Cargo.toml", "");
    fixture.write("Makefile", "");
    assert_eq!(fixture.output_of(&["init"]).1, Some(0));
    let text = fs::read_to_string(fixture.path("ripple-watch.toml")).unwrap();
    assert!(text.contains("cargo") && text.contains("make"), "{text}");
    let (list, code) = fixture.output_of(&["run", "--list"]);
    assert_eq!(code, Some(0), "{list}");

    fixture.write("ripple-watch.toml", "mine");
    assert_eq!(fixture.output_of(&["init"]).1, Some(1));
    assert_eq!(fs::read_to_string(fixture.path("ripple-watch.toml")).unwrap(), "mine");
}

#[test]
fn init_works_in_an_unknown_project() {
    let fixture = Fixture::new();
    assert_eq!(fixture.output_of(&["init"]).1, Some(0));
    assert_eq!(fixture.output_of(&["check"]).1, Some(0));
}

#[test]
fn check_finds_problems_without_running_anything() {
    let fixture = Fixture::new();
    fixture.write_config(
        r#"
        [[rule]]
        name = "good"
        command = "echo run >> $LOG"
        [[rule]]
        name = "path"
        watch = ["missing"]
        command = "true"
        [[rule]]
        name = "program"
        command = ["no-such-program", "made-up-secret"]
        [[rule]]
        name = "hook"
        command = "true"
        on-failure = ["./no-such-hook"]
        [[rule]]
        name = "pattern"
        ignore = ["a{b"]
        command = "true"
        "#,
    );
    let (output, code) = fixture.output_of(&["check"]);
    assert_eq!(code, Some(2));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 5, "{output}");
    assert_eq!(lines[0], "good: ok");
    for (line, part) in lines[1..].iter().zip(["missing", "no-such-program", "no-such-hook", "a{b"]) {
        assert!(line.contains(part), "{line}");
    }
    assert!(!output.contains("made-up-secret"));
    assert!(fixture.runs().is_empty());
}

#[test]
fn events_are_logged_as_json_lines() {
    let fixture = Fixture::new();
    // Windows does not allow the quote in a name.
    let log = fixture.path(if cfg!(windows) { "events '.json" } else { "events \".json" });
    let script = "test ! -e broken || exit 3";
    let watch = fixture.watch(&["--json", log.to_str().unwrap()], &["sh", "-c", script, "made-up-secret"]);
    watch.wait_for_output("command ended");
    fixture.write("broken", "");
    watch.wait_for_output("exit status: 3");
    // The log is inside of the watched directory and must not cause runs.
    std::thread::sleep(std::time::Duration::from_millis(400));
    drop(watch);

    let text = fs::read_to_string(&log).unwrap();
    assert!(!text.contains("made-up-secret"));
    let program = "import json,sys\nfor line in sys.stdin:\n e=json.loads(line)\n \
                   print(e['event'], e.get('result'), e.get('exit_code'), len(e.get('changed',[])))";
    fs::write(fixture.path("read.py"), program).unwrap();
    let output = Command::new(PYTHON)
        .arg(fixture.path("read.py"))
        .stdin(fs::File::open(&log).unwrap())
        .output()
        .unwrap();
    let expected = "started None None 0\nended succeeded 0 0\nstarted None None 1\nended failed 3 0\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n"), expected, "{text}");
}

#[test]
fn json_to_stdout_names_the_rules() {
    let fixture = Fixture::new();
    fixture.write_config("[[rule]]\nname = \"one\"\ncommand = \"exec sleep 60\"\n");
    let (mut watch, stdout) = fixture.watch_with_piped_stdout(&["run", "--json=-"], &[]);
    watch.wait_for_output("running");
    watch.interrupt(support::SIGTERM);
    let output = std::io::read_to_string(stdout).unwrap();
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 2, "{output}");
    assert!(lines.iter().all(|line| line.contains("\"rule\":\"one\"")));
    assert!(lines[1].contains("\"result\":\"stopped\""));
}

#[test]
fn a_log_that_is_not_a_file_is_refused() {
    let fixture = Fixture::new();
    let mut watch = fixture.watch(&["--json", "."], &["true"]);
    assert_eq!(watch.wait_for_exit(), Some(1));
    watch.wait_for_output("regular file");
}

#[test]
fn completions_exist_for_three_shells() {
    let fixture = Fixture::new();
    for shell in ["bash", "zsh", "fish"] {
        let (script, code) = fixture.output_of(&["completions", shell]);
        assert_eq!(code, Some(0));
        assert!(script.contains("reload-signal") && script.contains("queue"), "{shell}");
    }
    assert_eq!(fixture.output_of(&["completions", "tcsh"]).1, Some(2));
}

/// Asks bash the way pressing Tab does.
fn complete_in_bash(fixture: &Fixture, words: &[&str]) -> String {
    let (script, _) = fixture.output_of(&["completions", "bash"]);
    let quoted: Vec<String> = words.iter().map(|word| format!("'{word}'")).collect();
    let question = format!(
        "{script}\nCOMP_WORDS=({}); COMP_CWORD={}; COMPREPLY=(); _ripple_watch; echo \"${{COMPREPLY[*]}}\"",
        quoted.join(" "),
        words.len() - 1
    );
    let output = Command::new(BASH).args(["-c", &question]).output().unwrap();
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

#[test]
fn bash_completes_options_and_values_but_not_those_of_the_command() {
    let fixture = Fixture::new();
    let complete = |words: &[&str]| complete_in_bash(&fixture, words);
    assert_eq!(complete(&["ripple-watch", "--on-b"]), "--on-busy");
    assert_eq!(complete(&["ripple-watch", "--clear", "--on-busy", "q"]), "queue");
    assert_eq!(complete(&["ripple-watch", "run", "--conf"]), "--config");
    assert_eq!(complete(&["ripple-watch", "completions", "f"]), "fish");
    assert_eq!(complete(&["ripple-watch", "make", "--on-b"]), "");
    assert_eq!(complete(&["ripple-watch", "--", "--on-b"]), "");
}
