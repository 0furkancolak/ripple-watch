use std::fs;

use super::*;

fn arguments_of(command: &Command) -> Vec<&OsStr> {
    command.get_args().collect()
}

#[test]
fn a_script_reaches_cmd_unchanged() {
    let command = command_for(&shell(r#"echo "a b" && echo c"#));
    assert_eq!(command.get_program(), "cmd.exe");
    assert_eq!(arguments_of(&command), ["/d", "/s", "/c", r#""echo "a b" && echo c""#]);
}

#[test]
fn only_a_script_with_one_line_is_accepted() {
    assert_eq!(check(&shell("\necho a\n")), Ok(()));
    assert!(check(&shell("echo a\necho b")).unwrap_err().contains("one line"));
}

#[test]
fn programs_are_found_without_their_extension() {
    let directory = tempfile::tempdir().unwrap();
    let tool = directory.path().join("tool");
    assert_eq!(find(tool.as_os_str()), None);
    // Windows would not start it, npm for example brings one along for other systems.
    fs::write(&tool, "").unwrap();
    assert_eq!(find(tool.as_os_str()), None);
    fs::write(directory.path().join("tool.cmd"), "").unwrap();
    assert_eq!(find(tool.as_os_str()), Some(directory.path().join("tool.cmd")));
    assert!(can_find("cmd".as_ref()) && can_find("cmd.exe".as_ref()));
}
