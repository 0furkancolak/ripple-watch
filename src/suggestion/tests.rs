use super::*;
use crate::ignore_rules::compile_patterns;

const BASE: &str = "/project";

fn suggest(name: &str) -> Option<String> {
    ignore_setting_for(&Path::new(BASE).join(name), Path::new(BASE), Destination::CommandLine)
}

#[cfg(unix)]
const UNUSUAL_NAME: &str = "[1]*?{x}\\.log";
/// Without the characters that Windows does not allow.
#[cfg(windows)]
const UNUSUAL_NAME: &str = "[1]{x}.log";
#[cfg(unix)]
const QUOTE: char = '\'';
#[cfg(windows)]
const QUOTE: char = '"';

#[test]
fn the_pattern_matches_exactly_the_path() {
    for name in ["state", "out/a b.txt", UNUSUAL_NAME, "#x#", "!keep", "ğüş"] {
        let argument = suggest(name).unwrap();
        let pattern = argument.trim_start_matches("-i ").trim_matches(QUOTE).to_string();
        let rules = compile_patterns(&[pattern], Path::new(BASE)).unwrap();

        assert!(rules.matched(Path::new(BASE).join(name), false).is_ignore(), "{argument}");
        assert!(!rules.matched(Path::new(BASE).join("sub").join(name), false).is_ignore(), "{argument}");
    }
}

#[cfg(windows)]
#[test]
fn directories_are_separated_as_in_ignore_files() {
    assert_eq!(suggest(r"out\a.txt").unwrap(), r#"-i "/out/a.txt""#);
}

#[cfg(windows)]
#[test]
fn names_that_a_shell_would_change_get_no_suggestion() {
    assert_eq!(suggest("%PATH%"), None);
    assert_eq!(suggest("$x"), None);
}

#[cfg(unix)]
#[test]
fn quotes_are_safe_for_a_shell() {
    assert_eq!(suggest("it's").unwrap(), r"-i '/it'\''s'");
}

#[test]
fn unsuitable_paths_get_no_suggestion() {
    assert_eq!(suggest("line\nbreak"), None);
    assert_eq!(suggest("space "), None);
    assert_eq!(suggest(""), None);
    assert_eq!(
        ignore_setting_for(Path::new("/elsewhere/a"), Path::new(BASE), Destination::CommandLine),
        None
    );
}

#[test]
fn a_rule_in_a_file_gets_a_toml_setting() {
    let suggest = |path: &str| ignore_setting_for(Path::new(path), Path::new("/base"), Destination::File);
    assert_eq!(suggest("/base/a b[1]"), Some(r"ignore = ['/a b\[1\]']".into()));
    assert_eq!(suggest("/base/it's"), None);
}
