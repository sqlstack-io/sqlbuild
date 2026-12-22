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

/// Which runs of one location and target to list.
#[derive(Clone, Debug)]
pub enum RunsListing {
    /// Newest first: at most this many, after the queue time and ID of a previous page's last run.
    Newest(u32, Option<(chrono::DateTime<chrono::Utc>, uuid::Uuid)>),
    /// Newest first like `Newest`, only the runs that select this node.
    Selecting(
        String,
        u32,
        Option<(chrono::DateTime<chrono::Utc>, uuid::Uuid)>,
    ),
    /// Queued runs in claim order, at most this many, each with its queue state.
    Queue(u32),
}

pub trait FamilyMember: serde::de::DeserializeOwned {
    fn run_id(&self) -> Uuid;
    fn version(&self) -> i64;
    fn status(&self) -> crate::groups::models::RunStatus;
    fn is_group(&self) -> bool;
}

/// A pinned execution identifying the scope to audit when a rerun is published.
pub trait RerunExecution: AdmissionRequest + serde::Serialize {
    fn job_key(&self) -> Option<&str>;
}

/// A worker's claim carries the host's pinned request on the wire.
pub trait WorkerClaim: serde::Serialize {
    type Request: AdmissionRequest;
    fn claimed(claim_id: Uuid, request: Self::Request, job_group_key: Option<String>) -> Self;
    fn claim_id(&self) -> Uuid;
    fn request(&self) -> &Self::Request;
}
