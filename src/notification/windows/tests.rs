use super::*;

/// Whether the notification appears on the screen cannot be seen here, only that Windows takes it.
#[test]
fn windows_takes_a_notification_with_texts_that_look_like_code() {
    let mut command = command("a'; exit 7; '", "$(exit 8)");
    let is_code = |text: &str| command.get_args().any(|argument| argument.to_string_lossy().contains(text));
    assert!(!is_code("exit 7") && !is_code("exit 8"));

    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
}
