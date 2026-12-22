use uuid::Uuid;
/// The audit event recording that `request_id` joined another republish; one per request ID, so a resent request finds it.
pub(crate) fn join_event(request_id: Uuid) -> Uuid {
    Uuid::new_v5(&request_id, b"location-work-joined")
}
