use super::*;
use crate::ignore_rules::DEFAULT_PATTERNS;
use crate::rule::OnBusy;

fn parse_words(words: &[&str]) -> Result<Request, String> {
    parse(words.iter().map(OsString::from))
}

fn parse_config(words: &[&str]) -> Rule {
    match parse_words(words) {
        Ok(Request::Watch(mut plan)) => plan.rules.remove(0),
        other => panic!("expected a watch request, got {other:?}"),
    }
}

#[test]
fn command_alone_uses_the_defaults() {
    let config = parse_config(&["cargo", "test"]);

    assert_eq!(config.paths, [PathBuf::from(".")]);
    assert_eq!(config.debounce, Duration::from_millis(100));
    assert_eq!(config.grace, Duration::from_secs(5));
    assert_eq!(config.command.program, "cargo");
    assert_eq!(config.command.arguments, ["test"]);
}

#[test]
fn options_are_read_and_repeatable() {
    let config = parse_config(&[
        "-w",
        "src",
        "--watch",
        "tests",
        "-i",
        "*.log",
        "--ignore",
        "tmp/",
        "--debounce",
        "20",
        "--grace",
        "0",
        "make",
    ]);

    assert_eq!(config.paths, [PathBuf::from("src"), PathBuf::from("tests")]);
    assert_eq!(config.ignore_patterns, ["*.log", "tmp/"]);
    assert_eq!(config.debounce, Duration::from_millis(20));
    assert_eq!(config.grace, Duration::ZERO);
}

#[test]
fn options_after_the_command_belong_to_the_command() {
    let config = parse_config(&["grep", "-w", "--help"]);
    assert_eq!(config.command.arguments, ["-w", "--help"]);
}

#[test]
fn double_dash_ends_the_options() {
    let config = parse_config(&["--", "-odd-name", "--"]);
    assert_eq!(config.command.program, "-odd-name");
    assert_eq!(config.command.arguments, ["--"]);
}

#[test]
fn help_and_version_need_no_command() {
    assert_eq!(parse_words(&["--help"]), Ok(Request::Help));
    assert_eq!(parse_words(&["-V"]), Ok(Request::Version));
}

#[test]
fn invalid_input_is_rejected() {
    let invalid: [&[&str]; 9] = [
        &[],
        &["--"],
        &[""],
        &["-w"],
        &["-w", "", "make"],
        &["--unknown", "make"],
        &["--debounce", "soon", "make"],
        &["--debounce", "-1", "make"],
        &["--grace", "600001", "make"],
    ];
    for words in invalid {
        assert!(parse_words(words).is_err(), "{words:?} was accepted");
    }
}

#[test]
fn long_options_accept_an_attached_value() {
    let config =
        parse_config(&["--watch=a=b", "--ignore=*.log", "--debounce=50", "--grace=0", "make", "--x=1"]);

    assert_eq!(config.paths, [PathBuf::from("a=b")]);
    assert_eq!(config.ignore_patterns, ["*.log"]);
    assert_eq!(config.debounce, Duration::from_millis(50));
    assert_eq!(config.grace, Duration::ZERO);
    assert_eq!(config.command.arguments, ["--x=1"]);
}

#[test]
fn attached_values_are_checked_too() {
    for option in ["--watch=", "--debounce=", "--debounce=soon", "--unknown=1", "--help=1", "--=1"] {
        assert!(parse_words(&[option, "make"]).is_err(), "{option:?} was accepted");
    }
}

#[test]
fn own_patterns_come_after_the_defaults() {
    let config = parse_config(&["-i", "!*~", "make"]);
    let patterns = config.all_ignore_patterns();
    assert_eq!(patterns.len(), DEFAULT_PATTERNS.len() + 1);
    assert_eq!(patterns.last().unwrap(), "!*~");

    let config = parse_config(&["--no-default-ignores", "-i", "*.log", "make"]);
    assert_eq!(config.all_ignore_patterns(), ["*.log"]);
}

#[test]
fn the_version_names_the_program() {
    assert!(VERSION.starts_with("ripple-watch "));
}

#[test]
fn behaviour_options_are_read() {
    let config = parse_config(&["make"]);
    assert_eq!(config.on_busy, OnBusy::Restart);
    assert!(!config.clear && !config.postpone && config.extensions.is_empty());

    let config =
        parse_config(&["--on-busy=queue", "--clear", "--postpone", "--exts=rs,.toml", "--exts", "c", "make"]);
    assert_eq!(config.on_busy, OnBusy::Queue);
    assert!(config.clear && config.postpone);
    assert_eq!(config.extensions, ["rs", "toml", "c"]);
}

#[test]
fn invalid_behaviour_options_are_rejected() {
    for option in ["--on-busy=wait", "--exts=", "--exts=rs,", "--exts=a/b", "--exts=.", "--clear=yes"] {
        assert!(parse_words(&[option, "make"]).is_err(), "{option:?} was accepted");
    }
}

#[test]
fn run_takes_names_and_a_file() {
    let selected = |config: &str, names: &[&str]| {
        let names = names.iter().map(|name| name.to_string()).collect();
        Ok(Request::Run(Selected { config: config.into(), names, options: Options::default() }))
    };
    assert_eq!(parse_words(&["run"]), selected("ripple-watch.toml", &[]));
    assert_eq!(parse_words(&["run", "a", "--config=x.toml", "b"]), selected("x.toml", &["a", "b"]));
    assert_eq!(parse_config(&["--", "run", "a"]).command.program, "run");
    assert!(parse_words(&["run", "--clear"]).unwrap_err().contains("--clear"));
}

#[test]
fn a_misplaced_option_is_named_without_its_value() {
    for words in [&["--token=made-up", "make"][..], &["run", "--token=made-up"]] {
        let error = parse_words(words).unwrap_err();
        assert!(error.contains("--token") && !error.contains("made-up"), "{error}");
    }
}
