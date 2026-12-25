use std::fs::File;
use std::io::{Read, Seek};

use super::*;

fn copy(input: &[u8]) -> Vec<u8> {
    let (reader, mut writer) = io::pipe().unwrap();
    let mut target: File = tempfile::tempfile().unwrap();
    let copy = target.try_clone().unwrap();
    let thread = thread::spawn(move || copy_lines(reader, "a | ", copy));
    writer.write_all(input).unwrap();
    drop(writer);
    thread.join().unwrap();
    target.rewind().unwrap();
    let mut output = Vec::new();
    target.read_to_end(&mut output).unwrap();
    output
}

#[test]
fn every_line_gets_the_prefix() {
    assert_eq!(copy(b"one\n\ntwo \xff\nrest"), b"a | one\na | \na | two \xff\na | rest\n");
}

#[test]
fn long_lines_are_broken_up() {
    let output = copy(&[b'x'; 20_000]);
    assert_eq!(output.iter().filter(|byte| **byte == b'\n').count(), 3);
    assert_eq!(output.iter().filter(|byte| **byte == b'x').count(), 20_000);
}
