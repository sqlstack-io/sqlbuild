use crate::argv::models::Stream;
use crate::terminal::_helpers::stream::{console_bytes, lost_stdout, write_stream};
use crate::terminal::models::LostStdout;
use std::io;
/// Write each text in order and flush it; errors on stderr are ignored, as Python's are.
pub fn write_output(writes: &[(Stream, &str)]) -> Option<LostStdout> {
    let encoded: Vec<(Stream, Vec<u8>)> = writes
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(stream, text)| (*stream, console_bytes(text)))
        .collect();
    let total: usize = encoded
        .iter()
        .filter(|(stream, _)| *stream == Stream::Stdout)
        .map(|(_, bytes)| bytes.len())
        .sum();
    let mut lost: Option<LostStdout> = None;
    for (stream, bytes) in &encoded {
        let written: io::Result<()> = match (stream, &lost) {
            (Stream::Stdout, Some(_)) => Ok(()),
            _ => write_stream(*stream, bytes),
        };
        if let (Stream::Stdout, Err(error)) = (stream, written) {
            lost = Some(lost_stdout(total, &error));
        }
    }
    lost
}
