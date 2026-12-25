use super::*;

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
