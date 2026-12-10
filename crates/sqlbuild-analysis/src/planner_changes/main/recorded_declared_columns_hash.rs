//! Read the declared-columns hash a fingerprint recorded.

use sqlbuild_core::fingerprint_identity::constants::DECLARED_COLUMNS_METADATA_KEY;

use crate::planner_changes::main::recorded_metadata_hash::recorded_metadata_hash;

/// The recorded declared-columns hash, when the metadata holds one as a string.
pub fn recorded_declared_columns_hash(metadata_json: Option<&str>) -> Option<String> {
    recorded_metadata_hash(metadata_json, DECLARED_COLUMNS_METADATA_KEY)
}
