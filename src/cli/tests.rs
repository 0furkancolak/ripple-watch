use super::*;

fn parse_words(words: &[&str]) -> Result<Request, String> {
    parse(words.iter().map(OsString::from))
}

fn parse_config(words: &[&str]) -> Config {
    match parse_words(words) {
        Ok(Request::Watch(config)) => config,
        other => panic!("expected a watch request, got {other:?}"),
    }
}

#[test]
fn command_alone_uses_the_defaults() {
    let config = parse_config(&["cargo", "test"]);

    assert_eq!(config.paths, [PathBuf::from(".")]);
    assert_eq!(config.debounce, DEFAULT_DEBOUNCE);
    assert_eq!(config.grace, DEFAULT_GRACE);
    assert_eq!(config.program, "cargo");
    assert_eq!(config.arguments, ["test"]);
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
    assert_eq!(config.arguments, ["-w", "--help"]);
}

#[test]
fn double_dash_ends_the_options() {
    let config = parse_config(&["--", "-odd-name", "--"]);
    assert_eq!(config.program, "-odd-name");
    assert_eq!(config.arguments, ["--"]);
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
