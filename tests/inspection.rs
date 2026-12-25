//! Which files and changes count, and why.

mod support;

use std::fs;

use support::Fixture;

#[test]
fn only_the_chosen_kinds_of_change_run_the_command() {
    let fixture = Fixture::new();
    fixture.write("old", "");
    let _watch = fixture.watch_and_log_runs(&["--events", "create"]);
    fixture.wait_for_runs(1);
    fixture.write("old", "new");
    fs::remove_file(fixture.path("old")).unwrap();
    fixture.assert_no_more_runs(1);
    fixture.write("new", "");
    fixture.wait_for_runs(2);
    fixture.write("new", "changed");
    fixture.assert_no_more_runs(2);
}

#[test]
fn saving_through_a_temporary_file_is_a_change_and_nothing_else() {
    let fixture = Fixture::new();
    fixture.write("a", "");
    let script = fixture.script("echo \"$RIPPLE_WATCH_CHANGED_PATHS\" | wc -w >> $LOG");
    let created = fixture.watch(&["--postpone", "--events", "create,remove"], &["sh", "-c", &script]);
    created.wait_for_output("waiting for a change");
    let save = || {
        fixture.write("a.tmp", "new");
        fs::rename(fixture.path("a.tmp"), fixture.path("a")).unwrap();
    };
    save();
    fixture.assert_no_more_runs(0);
    drop(created);
    let changed = fixture.watch(&["--postpone", "--events=change"], &["sh", "-c", &script]);
    changed.wait_for_output("waiting for a change");
    save();
    assert_eq!(fixture.wait_for_runs(1)[0].trim(), "1");
}

#[test]
fn a_removed_directory_counts_for_its_files() {
    let fixture = Fixture::new();
    fixture.write("dir/deep/a", "");
    let watch = fixture.watch_and_log_runs(&["--postpone", "--events", "remove"]);
    watch.wait_for_output("waiting for a change");
    let outside = tempfile::tempdir().unwrap();
    fixture.write("b", "");
    fixture.assert_no_more_runs(0);
    fs::rename(fixture.path("dir"), outside.path().join("dir")).unwrap();
    fixture.wait_for_runs(1);
}

#[test]
fn a_change_that_does_not_count_leaves_the_command_alone() {
    let fixture = Fixture::new();
    let script = fixture.script("echo run >> $LOG; exec sleep 60");
    let options = ["--events", "remove", "--poll", "50"];
    let _watch = fixture.watch(&options, &["sh", "-c", &script]);
    fixture.wait_for_runs(1);
    fixture.write("a", "");
    fixture.assert_no_more_runs(1);
    fs::remove_file(fixture.path("a")).unwrap();
    fixture.wait_for_runs(2);
}

#[test]
fn list_shows_the_watched_files() {
    let fixture = Fixture::new();
    for name in ["src/a.rs", "src/b.txt", "target/c.rs", ".git/d.rs", "e.rs~"] {
        fixture.write(name, "");
    }
    fixture.write(".gitignore", "target/\n");
    assert_eq!(fixture.output_of(&["--list"]), (".gitignore\nsrc/a.rs\nsrc/b.txt\n".into(), Some(0)));
    assert_eq!(fixture.output_of(&["--list", "--exts", "rs", "make"]).0, "src/a.rs\n");

    let rule = |name: &str, path: &str| {
        format!("[[rule]]\nname = \"{name}\"\nwatch = [\"{path}\"]\ncommand = \"echo run >> $LOG\"\n")
    };
    fixture.write_config(&(rule("one", "src") + &rule("two", ".gitignore")));
    assert_eq!(
        fixture.output_of(&["run", "--list"]).0,
        "one | src/a.rs\none | src/b.txt\ntwo | .gitignore\n"
    );
    assert_eq!(fixture.output_of(&["run", "--list", "two"]).0, ".gitignore\n");
    assert!(fixture.runs().is_empty());
}

#[test]
fn explain_tells_why_a_file_does_not_count() {
    let fixture = Fixture::new();
    fixture.write(".gitignore", "target/\n*.log\n!keep.log\n");
    fixture.write("src/.gitignore", "secret\n");
    let root = fixture.path("").canonicalize().unwrap();
    let root = root.display();
    let cases = [
        ("src/a.rs", "watched".to_string()),
        ("keep.log", "watched".into()),
        ("target/x/y.rs", format!("ignored, target matches \"target/\" in {root}/.gitignore")),
        ("a.log", format!("ignored, a.log matches \"*.log\" in {root}/.gitignore")),
        ("src/secret", format!("ignored, src/secret matches \"secret\" in {root}/src/.gitignore")),
        ("src/a.rs~", "ignored, src/a.rs~ matches \"*~\" of the default patterns".into()),
        ("src/b.tmp", "ignored, src/b.tmp matches \"*.tmp\" of the patterns given with -i".into()),
        (".git/config", "ignored, .git belongs to git".into()),
        ("/etc", "not below a watched path".into()),
    ];
    for (path, reason) in cases {
        let (output, code) = fixture.output_of(&["-i", "*.tmp", "--explain", path]);
        assert_eq!(output, format!("{path}: {reason}\n"));
        assert_eq!(code, Some(if reason == "watched" { 0 } else { 1 }), "{path}");
    }
    let (output, _) = fixture.output_of(&["--exts=rs", "--explain", "src/a.txt"]);
    assert_eq!(output, "src/a.txt: the extension is not one of rs\n");
    let (output, _) = fixture.output_of(&["-w", "src", "--explain", "src/../src/a"]);
    assert_eq!(output, "src/../src/a: watched\n");
}
