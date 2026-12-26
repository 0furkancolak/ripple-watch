use std::collections::BTreeSet;
use std::ffi::OsString;

use super::*;
use crate::cli;

fn options_in_usage() -> BTreeSet<&'static str> {
    let words = cli::USAGE.split(|character: char| !character.is_ascii_alphabetic() && character != '-');
    words.filter(|word| word.starts_with('-') && word.len() > 1 && *word != "--").collect()
}

#[test]
fn the_help_names_exactly_these_options() {
    let known: BTreeSet<&str> =
        OPTIONS.iter().flat_map(|option| option.short.into_iter().chain([option.long])).collect();
    assert_eq!(options_in_usage(), known);
}

#[test]
fn every_option_is_read_where_it_belongs() {
    for option in &OPTIONS {
        let value = match option.value {
            Value::None => None,
            Value::OneOf(values) => values.first().copied(),
            Value::Path | Value::Text => Some("100"),
        };
        let argument = value.map_or(option.long.to_string(), |value| format!("{}={value}", option.long));
        let parse = |words: &[&str]| cli::parse(words.iter().map(OsString::from));
        let as_rule = parse(&[&argument, "make"]);
        let with_run = parse(&["run", &argument]);
        let is_missing_here = cfg!(windows) && option.long == "--reload-signal";
        assert_eq!(
            as_rule.is_ok(),
            option.scope != Scope::File && !is_missing_here,
            "{argument}: {as_rule:?}"
        );
        assert_eq!(with_run.is_ok(), option.scope != Scope::Rule, "{argument}: {with_run:?}");
    }
}
