//! Fingerprint metadata JSON without the comments hash key, if present.

use pyo3::pyfunction;
use sqlbuild_analysis::planner_changes::main::without_comments_hash::without_comments_hash as without_hash;

/// Fingerprint metadata JSON without the comments hash key, if present.
#[pyfunction]
pub fn without_comments_hash(metadata_json: &str) -> String {
    without_hash(metadata_json)
}
