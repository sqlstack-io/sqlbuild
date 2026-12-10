//! Record a hash in fingerprint metadata.

use serde_json::Value;

use sqlbuild_core::fingerprint_identity::main::{
    canonical_text::canonical_text, decoded_object::decoded_object,
};

/// Canonical metadata JSON that also records `hash` under `key`; text that is not an object is returned unchanged.
pub fn with_metadata_hash(metadata_json: &str, key: &str, hash: &str) -> String {
    match decoded_object(metadata_json) {
        Ok(Some(mut object)) => {
            object.insert(key.to_owned(), Value::String(hash.to_owned()));
            canonical_text(object)
        }
        _ => metadata_json.to_owned(),
    }
}
