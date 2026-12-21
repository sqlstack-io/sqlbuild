use serde::{Deserialize, Serialize};
use uuid::Uuid;
/// Progress reports on one claimed plan or republish, sent from their own thread until dropped; `stop_marker` appears once the server fences the work, so a plan in another process stops at its next step, and is removed on drop.
#[derive(Debug)]
pub struct WorkProgressPings {
    pub(crate) step: std::sync::Arc<std::sync::Mutex<String>>,
    pub(crate) fenced: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub stop_marker: std::path::PathBuf,
    pub(crate) stop: tokio::sync::watch::Sender<bool>,
    pub(crate) thread: Option<std::thread::JoinHandle<()>>,
}

impl WorkProgressPings {
    /// Report `step` from the next ping on.
    pub fn set_step(&self, step: &str) {
        let mut current = self
            .step
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        step.clone_into(&mut current);
    }

    /// Whether the server refused a ping because the claim ended or the work stalled.
    pub fn fenced(&self) -> bool {
        self.fenced.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Drop for WorkProgressPings {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        let _ = self.thread.take().map(std::thread::JoinHandle::join);
        let _ = std::fs::remove_file(&self.stop_marker);
    }
}

/// Unfinished work's last reported step, absent until its location reports one, and its age.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct WorkProgress {
    pub step: Option<String>,
    pub elapsed_seconds: i64,
}

/// A location's report that it is still working on a claimed plan or republish.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationWorkProgress {
    pub claim_id: Uuid,
    pub session_id: Uuid,
    pub step: String,
}
/// A target's newest check-in across its instances; absent before its first.
#[derive(Debug, Deserialize)]
pub(crate) struct LastCheckIn {
    pub(crate) last_seen_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct WatchdogLocation {
    pub location_id: Uuid,
    pub target: String,
    pub last_seen_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LocationWorkPoll {
    pub session_id: Uuid,
    pub target: String,
    /// Which work this poll takes.
    pub scope: LocationWorkScope,
    /// Plans this session's other plan slots are working on, which this poll leaves to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<Uuid>,
}

/// Which work a location takes in one poll.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocationWorkScope {
    /// Every kind of work, while the location serves a publication of its current files.
    All,
    /// Every kind of work but plans and previews, which the location's plan slots take.
    Work,
    /// Only plans and previews, taken by one of the location's plan slots.
    Plans,
    /// Only republishes, while the location has no publication of its current files.
    RepublishOnly,
}
#[derive(Debug, Deserialize)]
pub struct StoredLocationWork<R> {
    #[serde(flatten)]
    pub record: R,
    pub claim_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub claimed_until: Option<chrono::DateTime<chrono::Utc>>,
    pub last_progress_at: Option<chrono::DateTime<chrono::Utc>>,
    pub progress_step: Option<String>,
    /// 1 when the work stalled at the transaction's time.
    pub stalled: i64,
}
/// A person asks a location for one named read-only operation, such as a connection test.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PersonWorkRequest {
    pub request_id: Uuid,
    pub reason: String,
}
/// Where a republish request stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepublishState {
    /// Waiting for the location to take it, or to finish publishing.
    Pending,
    Published,
    Failed,
    /// No location took it before it expired.
    Expired,
}

/// A republish request and its result once the location has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RepublishStatus {
    pub request_id: Uuid,
    pub location_id: Uuid,
    pub target: String,
    pub state: RepublishState,
    pub requested_by: String,
    pub reason: String,
    pub requested_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// While the republish waits: the step its location last reported and how long ago it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<WorkProgress>,
}

/// What a republish client sends: a new request, or a read of one that holds open while it is pending.
#[derive(Clone, Copy, Debug)]
pub enum RepublishCall<'a> {
    Request(&'a PersonWorkRequest),
    Read { request_id: Uuid, wait: u64 },
}
#[derive(Debug, Deserialize)]
pub(crate) struct JoinedRow {
    pub(crate) actor: String,
    pub(crate) joined: Uuid,
    pub(crate) location_id: Uuid,
    pub(crate) target: String,
    pub(crate) reason: String,
    pub(crate) requested_by: String,
}

/// A request that joined another republish: the one it joined, where it asked, and who asked and why.
#[derive(Debug)]
pub struct JoinedRequest {
    pub joined: Uuid,
    pub scope: (Uuid, String),
    pub actor: String,
    pub requested_by: String,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WaitingRow {
    pub(crate) request_id: Uuid,
}
/// `status` as the request that joined it reads it: the republish's progress and outcome, under the caller's own ID, name and reason, so it shows nothing of whoever asked first.
impl JoinedRequest {
    pub fn as_asked(
        status: RepublishStatus,
        request_id: Uuid,
        joined: Option<JoinedRequest>,
    ) -> RepublishStatus {
        let Some(joined) = joined else {
            return status;
        };
        RepublishStatus {
            request_id,
            requested_by: joined.requested_by,
            reason: joined.reason,
            ..status
        }
    }
}
/// One stalled row `fail_stalled_work` finishes.
#[derive(Debug, Deserialize)]
pub struct StalledRow<R> {
    pub request_id: Uuid,
    #[serde(flatten)]
    pub work: StoredLocationWork<R>,
}
#[derive(Debug, Deserialize)]
pub struct InstallationHealth {
    pub installation_id: Uuid,
    /// Distinguishes one leaderless outage from the next.
    pub lease_expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub leader: i64,
}

#[derive(Debug, Deserialize)]
pub struct WatchdogTrigger<D> {
    pub trigger_id: Uuid,
    pub definition_json: D,
    pub next_due_at: Option<chrono::DateTime<chrono::Utc>>,
}
