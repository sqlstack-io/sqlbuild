//! CPython's UTF-8 decoder error for an authored file's bytes.

use crate::tree::models::ReadFailure;
use dagnet_core::text::errors::TextDecodeError;

/// CPython's UTF-8 decoder error: the range and reason it reports for the first bad sequence.
pub fn decode_failure(bytes: Vec<u8>, error: TextDecodeError) -> ReadFailure {
    let start: usize = error.valid_up_to;
    let (end, reason): (usize, &'static str) = match error.error_len {
        None => (bytes.len(), "unexpected end of data"),
        Some(length) if !is_lead_byte(bytes[start]) => (start + length, "invalid start byte"),
        Some(length) => (start + length, "invalid continuation byte"),
    };
    ReadFailure::Decode {
        bytes,
        start,
        end,
        reason,
    }
}

/// Whether a byte may start a UTF-8 sequence (ASCII never fails to decode).
fn is_lead_byte(byte: u8) -> bool {
    (0xC2..=0xF4).contains(&byte)
}
