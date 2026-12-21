use crate::runs::constants::FILE_SLOT_PREFIX;
use uuid::Uuid;
/// The one slot of a local database file, shared by every target of the location that writes it: one process opens the file at a time.
pub(crate) fn file_slot_key(location_id: Uuid, file: &str) -> String {
    format!("{FILE_SLOT_PREFIX}{location_id}:{file}")
}

/// A pool's slots in its run's location and target: pools belong to their project.
pub(crate) fn slot_key(location_id: Uuid, target: &str, pool: &str) -> String {
    format!("{location_id}/{target}/{pool}")
}
