//! The hash a location and its server both give one warehouse history record, so a reconcile compares hashes instead of sending rows.

use sqlbuild_recall::records::main::sha256_hex::sha256_hex;

use crate::store::errors::ControlError;
use crate::warehouse_metadata::constants::RECORD_HASH_CHARS;

/// The first 128 bits, in hex, of the SHA-256 of `record`'s JSON as its typed struct writes it, a `WarehouseHistoryRecord` writing its variant's: the same fields in the same order on both sides, whatever order the reader or the wire gave them.
pub fn record_hash(record: &impl serde::Serialize) -> Result<String, ControlError> {
    let bytes: Vec<u8> =
        serde_json::to_vec(record).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let mut hash: String = sha256_hex(&bytes);
    hash.truncate(RECORD_HASH_CHARS);
    Ok(hash)
}
