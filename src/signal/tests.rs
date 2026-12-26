use super::*;

#[cfg(unix)]
#[test]
fn names_are_read_in_several_spellings() {
    for text in ["HUP", "SIGHUP", "hup"] {
        assert_eq!(Signal::parse(text).unwrap().number, libc::SIGHUP);
    }
    assert_eq!(Signal::parse("term").unwrap(), Signal::TERM);
    for text in ["", "SIG", "STOP", "15"] {
        assert!(Signal::parse(text).unwrap_err().contains("USR1"), "{text}");
    }
}

#[cfg(windows)]
#[test]
fn only_what_windows_can_do_is_accepted() {
    assert_eq!(Signal::parse("SIGTERM").unwrap(), Signal::TERM);
    assert_eq!(Signal::parse("kill").unwrap(), Signal::KILL);
    assert!(Signal::parse("HUP").unwrap_err().contains("KILL, TERM"));
}
