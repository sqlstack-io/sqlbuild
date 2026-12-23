//! Run facts a host-independent run core reads.

use std::collections::BTreeMap;

use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

use crate::run_core::runs::models::{ChangeView, NodeOutcome};

/// The `(message, phase)` failure and the warnings a node's finishing fact reports.
pub(crate) type NodeReport = ((Option<String>, Option<String>), Vec<String>);

/// A failed node's error text and failure phase, both `None` once its fact was pruned or when this release can't read it.
pub(crate) type NodeFailure = (Option<String>, Option<String>);

/// Each group node's outcome and the node whose failure skipped it, by node key, as `run_verdict` reads them.
pub(crate) type GroupNodeFacts =
    BTreeMap<String, (crate::run_core::runs::models::NodeOutcome, Option<String>)>;

/// How a group run whose members have all ended ends.
#[derive(Debug)]
pub(crate) enum GroupVerdict {
    /// Someone cancelled the group run.
    Cancelled,
    Failed,
    /// Members were cancelled, and nothing failed: the group ends cancelled, naming them.
    MembersCancelled,
    Warn,
    Success,
}

/// One scheduler event of a listed run, read once for the listing: its type, its run and its payload.
pub(crate) type SchedulerEvent = (String, uuid::Uuid, serde_json::Value);

/// A run change the host stores, as the run core reads it.
pub trait RunChangeKind:
    Clone + serde::Serialize + serde::de::DeserializeOwned + Send + Sync
{
    /// The change by reference, as the run core matches on it.
    fn view(&self) -> ChangeView<'_>;
    /// The event type the change is recorded under.
    fn event_type(&self) -> &'static str;
    /// Work inside the run moved on, leaving the run's own status as it was.
    fn is_progress(&self) -> bool;
    /// The change a stored fact's payload holds; none when the fact is gone, such as after its history was pruned.
    fn stored(payload: &serde_json::Value) -> Result<Option<Self>, ControlError>;
    /// The failure and warnings a node's finishing fact reports; neither for any other change.
    fn node_report(self) -> NodeReport;
    /// The error text and failure phase a node's finishing fact gives it.
    fn node_failure(self) -> NodeFailure;
    /// The node or check the change is about, keyed `<kind>:<name>`.
    fn node_key(&self) -> Option<&str>;
    /// The node or check the change finishes, and how it ended.
    fn finished_node(&self) -> Option<(&str, NodeOutcome)>;
}

/// A worker's or the server's change to one run, as the run core reads it.
pub trait ChangeRequestFields:
    dagnet_server::runs::types::StopEvent + serde::Serialize + Clone + Send + Sync
{
    type Change: RunChangeKind;
    fn event_id(&self) -> Uuid;
    fn run_id(&self) -> Uuid;
    fn claim_id(&self) -> Option<Uuid>;
    fn change(&self) -> &Self::Change;
}

/// A run as the host stores and lists it, read and filled in by the run core.
pub trait RunRecordFields: Send + Sync {
    fn run_id(&self) -> Uuid;
    /// Someone asked to cancel the run.
    fn cancel_requested(&self) -> bool;
    /// Record until when the run's steps are stopping and, when someone cancelled it, who, why and whether they forced it.
    fn set_cancellation(
        &mut self,
        stopping_until: Option<chrono::DateTime<chrono::Utc>>,
        cancellation: Option<dagnet_server::runs::models::Cancellation>,
    );
    fn kind(&self) -> crate::run_core::runs::models::RunKind;
    fn status(&self) -> dagnet_server::groups::models::RunStatus;
    /// The group run a member belongs to; none for any other run.
    fn parent_run_id(&self) -> Option<Uuid>;
    /// Record how the server stopped the run's worker.
    fn set_worker_stop(&mut self, stop: Option<crate::run_core::runs::models::WorkerStop>);
    /// Record what a group member read without waiting for when it started.
    fn set_not_waited_for(
        &mut self,
        facts: Vec<crate::run_core::group_outcomes::models::NotWaitedFor>,
    );
    /// Record why the run ended as it did and the help its worker sent on its failure.
    fn set_reason(
        &mut self,
        reason_code: Option<crate::run_core::runs::models::RunReasonCode>,
        help: Option<String>,
    );
}
