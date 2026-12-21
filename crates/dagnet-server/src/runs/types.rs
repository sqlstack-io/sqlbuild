use uuid::Uuid;
/// Read the cancellation and grace period from a host's validated change request.
pub trait StopEvent: serde::de::DeserializeOwned {
    fn cancellation(self) -> Option<(Uuid, (String, String, bool))>;
    fn stopping(self) -> Option<(String, u32)>;
}

pub trait AdmissionRequest: serde::de::DeserializeOwned {
    fn ready_at(&self, now: chrono::DateTime<chrono::Utc>) -> bool;
    fn admission(&self) -> crate::runs::models::Admission<'_>;
}

/// Queued candidates with their local database file and whether their parent still awaits admission, plus records that failed to decode.
pub type QueuedPage<R> = (
    Vec<(crate::runs::models::QueueCandidate<R>, Option<String>, bool)>,
    Option<(Uuid, String)>,
);
