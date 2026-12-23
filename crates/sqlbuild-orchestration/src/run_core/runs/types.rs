//! Run facts a host-independent run core reads.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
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

/// Each listed node's materialization, by snapshot and node key.
pub type NodeMaterializations = BTreeMap<Uuid, BTreeMap<String, String>>;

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

/// A node of a listed run, as the run core reads and fills it in.
pub trait ListedNodeFields: Send + Sync {
    fn node_key(&self) -> &str;
    fn started_at(&self) -> Option<chrono::DateTime<chrono::Utc>>;
    fn error_code(&self) -> Option<&str>;
    /// Record the worker's message for a node that failed unstarted for a missing secret.
    fn set_missing_secret(&mut self, message: Option<String>);
}

/// One listed run's nodes, as the run core reads and fills them in.
pub trait ListedRunNodesFields: Send + Sync {
    type Node: ListedNodeFields;
    fn run_id(&self) -> Uuid;
    fn nodes(&self) -> &[Self::Node];
    fn nodes_mut(&mut self) -> &mut [Self::Node];
}

/// What storing one run event did, as the run core settles it.
#[derive(Clone, Copy, Debug)]
pub struct AppendedEvent {
    /// The store held the event and this one is new.
    pub inserted: bool,
    pub storage_id: Option<i64>,
    /// The store already held a different fact under the event's ID.
    pub conflicting: bool,
}

/// The host a run core stores its runs' events in.
pub trait RunHost: Send + Sync + 'static {
    /// A run's frozen request, as its row stores it.
    type Request: RunRequestFields;
    /// How the plan the run reports may change its nodes.
    fn planned_nodes(request: &Self::Request) -> crate::run_core::runs::models::PlannedNodes;
    /// How the keys of checks, which get their node rows from their facts once they run, start.
    const CHECK_KEY_PREFIX: &'static str;
    /// The request's own frozen inputs rewrite history, which its stored row records.
    fn rewrites_own_history(request: &Self::Request) -> bool;
    /// Each listed node's materialization, by snapshot, where its definition names one.
    fn node_materializations(
        transaction: ControlTransaction,
        listed: &BTreeMap<Uuid, BTreeSet<String>>,
    ) -> impl Future<Output = Result<(ControlTransaction, NodeMaterializations), ControlError>> + Send;
    /// Each snapshot's local database file, for the targets that open one from a single process.
    fn database_files(
        transaction: ControlTransaction,
        snapshot_ids: &BTreeSet<Uuid>,
    ) -> impl Future<Output = Result<(ControlTransaction, BTreeMap<Uuid, String>), ControlError>> + Send;
    /// Store one event after the last one of its invocation.
    fn append_event(
        transaction: ControlTransaction,
        event: dagnet_server::events::models::ControlEvent<'_>,
    ) -> impl Future<Output = Result<(ControlTransaction, AppendedEvent), ControlError>> + Send;
    /// Store new events of one invocation in a fixed number of statements; each event's storage ID, in order.
    fn append_events<'a>(
        transaction: ControlTransaction,
        invocation: (
            &'a str,
            Vec<dagnet_server::events::models::ControlEvent<'a>>,
        ),
    ) -> impl Future<Output = Result<(ControlTransaction, Vec<i64>), ControlError>> + Send;
    /// Store events of any number of invocations in statements that do not grow with their number; each event's outcome, in order.
    fn append_events_of_runs(
        transaction: ControlTransaction,
        events: Vec<dagnet_server::events::models::ControlEvent<'_>>,
    ) -> impl Future<Output = Result<(ControlTransaction, Vec<AppendedEvent>), ControlError>> + Send;
}

/// A run's frozen request, as the run core reads and changes it.
pub trait RunRequestFields:
    dagnet_server::runs::types::AdmissionRequest + Clone + serde::Serialize + Send + Sync
{
    /// The pools the run takes slots of, by name.
    fn pools(&self) -> &BTreeMap<String, dagnet_server::declarations::models::PoolSlots>;
    fn pools_mut(
        &mut self,
    ) -> &mut BTreeMap<String, dagnet_server::declarations::models::PoolSlots>;
    fn run_id(&self) -> Uuid;
    fn snapshot_id(&self) -> Uuid;
    /// The nodes the run selects.
    fn selection(&self) -> &BTreeSet<String>;
    /// The nodes the run writes.
    fn write_set(&self) -> &BTreeSet<String>;
    /// The target the run builds.
    fn target(&self) -> &str;
    /// The request as its queued row stores it, with `pending` nodes and the `stored` request.
    fn queued_run(
        &self,
        pending: usize,
        stored: serde_json::Value,
    ) -> dagnet_server::runs::models::QueuedRun<'_>;
}
