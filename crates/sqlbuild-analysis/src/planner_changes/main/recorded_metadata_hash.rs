//! Read a hash a fingerprint recorded in its metadata.

use serde_json::Value;

use sqlbuild_core::fingerprint_identity::main::decoded_object::decoded_object;

/// The hash recorded under `key`, when the metadata holds one as a string.
pub fn recorded_metadata_hash(metadata_json: Option<&str>, key: &str) -> Option<String> {
    match decoded_object(metadata_json?) {
        Ok(Some(object)) => match object.get(key) {
            Some(Value::String(hash)) => Some(hash.clone()),
            _ => None,
        },
        _ => None,
    }
}
