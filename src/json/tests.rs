use super::*;

#[test]
fn every_type_is_written() {
    let object = Object::new()
        .text("a", "x \"\\ ü\n")
        .number("b", -1)
        .flag("c", true)
        .list("d", ["1".to_string(), "2".to_string()])
        .list("e", []);
    assert_eq!(object.finish(), r#"{"a":"x \"\\ ü\u000a","b":-1,"c":true,"d":["1","2"],"e":[]}"#);
}
