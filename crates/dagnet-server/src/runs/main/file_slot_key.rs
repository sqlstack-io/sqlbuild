use crate::runs::constants::FILE_SLOT_PREFIX;
use uuid::Uuid;
/// The one slot of a local database file, shared by every target of the location that writes it: one process opens the file at a time.
pub fn file_slot_key(location_id: Uuid, file: &str) -> String {
    format!("{FILE_SLOT_PREFIX}{location_id}:{file}")
}
