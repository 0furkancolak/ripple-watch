use super::*;

fn command(words: &[&str]) -> CommandLine {
    CommandLine { program: words[0].into(), arguments: words[1..].iter().map(Into::into).collect() }
}

#[test]
fn values_are_put_in_once_and_literally() {
    let files = [PathBuf::from("/a/{name}"), PathBuf::from("/a/-x")];
    let filled = fill(&command(&["p", "{path}", "in={dir}/{name}", "{dir}", "{other}"]), &files);
    assert_eq!(filled.arguments, ["/a/-x", "/a/{name}", "in=/a/-x", "in=/a/{name}", "/a", "{other}"]);
}

#[cfg(unix)]
#[test]
fn unusual_bytes_survive() {
    use std::os::unix::ffi::OsStringExt;

    let file = PathBuf::from(OsString::from_vec(b"/a/\xff\n".to_vec()));
    assert_eq!(fill(&command(&["p", "{path}"]), std::slice::from_ref(&file)).arguments, [file.as_os_str()]);
}

#[test]
fn only_code_is_refused() {
    for words in [
        &["sh", "-c", "{path}"][..],
        &["/bin/bash", "-x", "-lc", "{path}"],
        &["env", "A=1", "sh", "-c", "a {dir}"],
        &["python3", "-c", "{name}"],
        &["{path}"],
    ] {
        assert!(check(&command(words)).is_err(), "{words:?}");
    }
    for words in
        [&["sh", "-c", "cat \"$1\"", "sh", "{path}"][..], &["gcc", "-c", "{path}"], &["python3", "{path}"]]
    {
        assert_eq!(check(&command(words)), Ok(()), "{words:?}");
    }
}
