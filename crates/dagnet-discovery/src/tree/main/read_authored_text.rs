//! Read an authored file as Python's `Path.read_text(encoding="utf-8")` does.

use crate::tree::main::decode_failure::decode_failure;
use crate::tree::main::read_failure::read_failure;
use crate::tree::models::ReadFailure;
use dagnet_core::text::main::decode_text::decode_text;
use std::path::Path;

/// The decoded text, or the error Python's read raises.
pub fn read_authored_text(path: &Path) -> Result<String, ReadFailure> {
    let bytes: Vec<u8> = std::fs::read(path).map_err(|error| read_failure(&error))?;
    decode_text(&bytes).map_err(|error| decode_failure(bytes, error))
}
