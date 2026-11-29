//! Cursor moves within the live area's footer.

/// Move from the end of the last of `drawn` footer lines to the start of footer line `line`.
pub(crate) fn cursor_to_line(drawn: usize, line: usize) -> String {
    if drawn == 0 {
        return String::new();
    }
    let up: usize = drawn.saturating_sub(1).saturating_sub(line);
    match up {
        0 => "\r".to_owned(),
        up => format!("\r\x1b[{up}A"),
    }
}
