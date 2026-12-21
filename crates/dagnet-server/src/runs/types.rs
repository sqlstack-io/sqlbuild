use uuid::Uuid;
/// Read the cancellation and grace period from a host's validated change request.
pub trait StopEvent: serde::de::DeserializeOwned {
    fn cancellation(self) -> Option<(Uuid, (String, String, bool))>;
    fn stopping(self) -> Option<(String, u32)>;
}

pub trait AdmissionRequest: serde::de::DeserializeOwned {
    fn admission(&self) -> crate::runs::models::Admission<'_>;
}
