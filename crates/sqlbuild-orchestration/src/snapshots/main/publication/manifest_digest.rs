//! The content address a publication of a snapshot input would have.

use crate::snapshots::_helpers::preparation::prepare_snapshot;
use crate::snapshots::models::SnapshotInput;
use crate::store::errors::ControlError;

/// The manifest digest of `input`, which its generation does not affect.
pub fn manifest_digest(input: &SnapshotInput) -> Result<String, ControlError> {
    Ok(prepare_snapshot(input)?.manifest_digest)
}
