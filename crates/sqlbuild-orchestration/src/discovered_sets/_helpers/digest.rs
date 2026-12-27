//! The digest that says whether a discover function's result changed.

use dagnet_core::digest::main::sha256_hex::sha256_hex;

use crate::snapshots::main::publication::canonical_json_bytes::canonical_json_bytes;
use dagnet_server::discovered_sets::models::DiscoveredResult;
use dagnet_store::store::errors::ControlError;

/// The SHA-256 of `result`'s canonical JSON: its items in order, its tags and `max_parallel`.
pub(crate) fn discovered_digest(result: &DiscoveredResult) -> Result<String, ControlError> {
    let value =
        serde_json::to_value(result).map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok(sha256_hex(&canonical_json_bytes(&value)?))
}
