use super::super::check;
use super::*;

fn command(words: &[&str]) -> CommandLine {
    CommandLine { program: words[0].into(), arguments: words[1..].iter().map(Into::into).collect() }
}

#[test]
fn code_of_cmd_and_powershell_is_refused() {
    for words in [
        &["cmd", "/c", "type", "{path}"][..],
        &[r"C:\Windows\System32\CMD.EXE", "/d", "/Ctype {path}"],
        &["cmd", "/d/c", "type {path}"],
        &["cmd", "/S/D/Ktype {path}"],
        &["cmd", "/q/R", "type", "{name}"],
        &["powershell", "-Command", "Get-Content", "{path}"],
        &["pwsh.exe", "{path}"],
        &["Python.exe", "-c", "{name}"],
    ] {
        assert!(check(&command(words)).is_err(), "{words:?}");
    }
    for words in [
        &["powershell", "-NoProfile", "-File", "lint.ps1", "{path}"][..],
        &["findstr", "/c:TODO", "{path}"],
        &["lint.cmd", "{path}"],
        &["cmd", "/d/q", "{path}"],
    ] {
        assert_eq!(check(&command(words)), Ok(()), "{words:?}");
    }
}
