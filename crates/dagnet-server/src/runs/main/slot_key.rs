use uuid::Uuid;
/// A pool's slots in its run's location and target: pools belong to their project.
pub fn slot_key(location_id: Uuid, target: &str, pool: &str) -> String {
    format!("{location_id}/{target}/{pool}")
}
