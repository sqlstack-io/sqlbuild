//! Record the declared-columns hash in fingerprint metadata.

use sqlbuild_core::fingerprint_identity::constants::DECLARED_COLUMNS_METADATA_KEY;

use crate::planner_changes::main::with_metadata_hash::with_metadata_hash;

/// Canonical metadata JSON that also records `declared_columns_hash`; text that is not an object is returned unchanged.
pub fn with_declared_columns_hash(metadata_json: &str, declared_columns_hash: &str) -> String {
    with_metadata_hash(
        metadata_json,
        DECLARED_COLUMNS_METADATA_KEY,
        declared_columns_hash,
    )
}
