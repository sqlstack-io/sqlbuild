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
