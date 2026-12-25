//! The trigger ID a published sensor takes from its location, target and name.

use uuid::Uuid;

/// The trigger ID a sensor named `name` publishes under in the location's `target`.
#[must_use]
pub(crate) fn sensor_trigger_id(location_id: Uuid, target: &str, name: &str) -> Uuid {
    Uuid::new_v5(
        &location_id,
        &serde_json::to_vec(&(target, "sensor", name)).unwrap_or_default(),
    )
}
