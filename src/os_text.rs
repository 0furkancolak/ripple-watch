//! Splits text of the system, which need not be valid Unicode.

use std::ffi::OsStr;

/// Splits around the first `separator`.
pub fn split_once<'a>(text: &'a OsStr, separator: &str) -> Option<(&'a OsStr, &'a OsStr)> {
    let bytes = text.as_encoded_bytes();
    let start = bytes.windows(separator.len()).position(|window| window == separator.as_bytes())?;
    let end = start + separator.len();
    // SAFETY: the bytes come from `as_encoded_bytes` and are only split right before and right after
    // a piece of valid UTF-8 that is not empty.
    let part = |bytes| unsafe { OsStr::from_encoded_bytes_unchecked(bytes) };
    Some((part(&bytes[..start]), part(&bytes[end..])))
}
