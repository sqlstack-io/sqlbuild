//! The previous compile's artifact stamps, moved under the directory that now holds the newest output.

use crate::compile_command::_helpers::artifacts::failed_output;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use std::path::Path;

/// The previous compile's artifact stamps, moved under the directory that now holds the newest output.
#[inline]
pub fn stamps_where_moved(target: &Path, stamps: Vec<PathStamp>) -> Vec<PathStamp> {
    failed_output::stamps_where_moved(target, stamps)
}
