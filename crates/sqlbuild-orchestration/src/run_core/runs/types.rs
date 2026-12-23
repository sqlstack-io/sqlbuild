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
pub type SchedulerEvent = (String, uuid::Uuid, serde_json::Value);

/// Each listed node's materialization, by snapshot and node key.
pub type NodeMaterializations = BTreeMap<Uuid, BTreeMap<String, String>>;

/// A job's `[retry]` policy, if it has one; an error when its snapshot's declarations can't be read.
pub type FailurePolicy =
    Result<Option<dagnet_server::declarations::models::OnFailure>, ControlError>;

/// The nodes a run builds, and the nodes it writes.
pub type NodeScope = (BTreeSet<String>, BTreeSet<String>);

/// A run's and its member runs' nodes changed since a version: the version the answer brings a page to, whether it holds every node, and the runs' nodes.
pub type NodeChanges<N> = (i64, bool, Vec<N>);

/// A host hook's future, boxed so a hook may publish run changes that call hooks again.
pub type HookFuture<'a, T> =
    std::pin::Pin<Box<dyn Future<Output = Result<T, ControlError>> + Send + 'a>>;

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
    /// The change that ends a node the run core decided on, such as a group's node as its members left it: no action, warnings or soft skip.
    fn node_ended(end: crate::run_core::runs::models::NodeEnd) -> Self;
    /// Someone, such as the server for a group, asked to cancel the run.
    fn cancel_requested(actor: String, reason: String) -> Self;
    /// The run started.
    fn started() -> Self;
    /// The scheduler's mark that the run's worker went silent.
    fn unresponsive() -> Self;
    /// The run's worker reported in again after going silent.
    fn recovered() -> Self;
    /// The run's members ignored `count` audit failures between them.
    fn audit_failures_ignored(count: u32) -> Self;
    /// A person's cancel that kills the run's worker now.
    fn force_cancel_requested(actor: String, reason: String) -> Self;
    /// A person's confirmation that a lost run's statements stopped, clearing `node_keys`.
    fn statements_confirmed_stopped(
        actor: String,
        from: crate::run_core::lost_runs::models::ConfirmedFrom,
        reason: String,
        node_keys: BTreeSet<String>,
    ) -> Self;
    /// The change that ends a run the run core decided on, without an exit code or help.
    fn run_ended(
        outcome: dagnet_server::runs::models::RunOutcome,
        reason: String,
        reason_code: Option<crate::run_core::runs::models::RunReasonCode>,
    ) -> Self;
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
    /// A change the server itself makes to run `run_id`, under the run's `claim_id` when it has one.
    fn server_change(event_id: Uuid, ids: (Uuid, Option<Uuid>), change: Self::Change) -> Self;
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
    /// Record the node counts by status a started group shows.
    fn set_node_counts(&mut self, counts: BTreeMap<String, i64>);
    /// The run's place in the queue and why it waits there.
    fn set_queue(&mut self, queue: crate::run_core::runs::models::RunQueueState);
    /// The nodes the run waits to write, with the runs holding them.
    fn set_waiting_for(&mut self, waits: Vec<dagnet_server::runs::models::NodeWait>);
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
    fn status(&self) -> &str;
    fn rows_affected(&self) -> Option<i64>;
    fn table_rows(&self) -> Option<i64>;
    fn no_change_reason(&self) -> Option<&str>;
    fn skipped_because_of(&self) -> Option<&str>;
    fn warning_count(&self) -> i64;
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
    /// Run `run_id`'s `nodes`, all of them when `whole`.
    fn listed(run_id: Uuid, whole: bool, nodes: Vec<Self::Node>) -> Self;
    fn into_nodes(self) -> Vec<Self::Node>;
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
    type Request: RunRequestFields + std::fmt::Debug + serde::de::DeserializeOwned;
    /// A change to a run, as its events store it.
    type Change: RunChangeKind;
    /// A worker's or the server's change to one run.
    type ChangeRequest: ChangeRequestFields<Change = Self::Change>;
    /// A worker's claim on a run.
    type Claim: dagnet_server::runs::types::WorkerClaim<Request = Self::Request>;
    /// The reason a run whose snapshot can't be read ends failed.
    const UNREADABLE_SNAPSHOT: &'static str;
    /// How the reason of a run whose stored record can't be read starts.
    const RUN_RECORD_UNREADABLE: &'static str;
    /// Why the server can't run snapshot `snapshot_id`, because another release than its own published it; none when it can.
    fn release_mismatch(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
    ) -> impl Future<Output = Result<(ControlTransaction, Option<String>), ControlError>> + Send;
    /// A run's row, as its listings show it.
    type Record: RunRecordFields + dagnet_server::runs::types::FamilyMember + Send;
    /// The columns a listed run's row reads beyond the run core's own, from `runs r` and `snapshots s`.
    const RUN_FIELDS: &'static str;
    /// A run's listed nodes.
    type RunNodes: ListedRunNodesFields<Node = Self::NodeRecord>;
    /// The tables a worker invocation's rows are stored in, each with an `invocation_id` and an `invocation_started_at`.
    fn invocation_tables() -> Vec<&'static str>;
    /// Add to listed `runs` what the host reads about them from its own stores.
    fn describe_records(
        transaction: ControlTransaction,
        runs: &mut [Self::Record],
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    /// Add to listed `runs` what the host reads from their scheduler `events`.
    fn describe_events(
        runs: &mut [Self::Record],
        events: &[SchedulerEvent],
    ) -> Result<(), ControlError>;
    /// A run's node row, as its listings show it.
    type NodeRecord: ListedNodeFields + Clone + std::fmt::Debug + serde::de::DeserializeOwned;
    /// The jobs, groups and triggers a snapshot declares, as the run core reads them.
    type Definitions: std::fmt::Debug + Send + Sync;
    /// A job's own declaration, which a group's flattens.
    type Job: std::fmt::Debug + Send + Sync;
    /// The group a group run runs, from its request or the snapshot's `definitions`.
    fn group_declaration<'a>(
        request: &'a Self::Request,
        definitions: &'a Self::Definitions,
    ) -> Option<&'a dagnet_server::groups::models::JobGroupDefinition<Self::Job>>;
    /// What checking one version against a member learns that the next check reuses, such as the starter's roles.
    type FitCache: Default + Send;
    /// The event a group run records a version one of its members passed over under.
    const VERSION_SKIPPED_EVENT: &'static str;
    /// The event a group run records a member starting on a newer version than the group under.
    const MEMBER_NEWER_VERSION_EVENT: &'static str;
    /// Whether the version in `row` can serve member `request` of group run `parent`, frozen again from it.
    fn refit_member(
        transaction: ControlTransaction,
        runs: (&Self::Request, &Self::Request),
        version: (&dagnet_store::store::types::Row, &mut Self::FitCache),
    ) -> impl Future<
        Output = Result<
            (
                ControlTransaction,
                crate::run_core::runs::models::VersionFit<Self::Request>,
            ),
            ControlError,
        >,
    > + Send;
    /// The version policy of group run `group`; none for every other run or when its snapshot can't be read.
    fn version_policy(
        transaction: ControlTransaction,
        group: &Self::Request,
    ) -> impl Future<
        Output = Result<
            (
                ControlTransaction,
                Option<dagnet_server::groups::models::VersionPolicy>,
            ),
            ControlError,
        >,
    > + Send;
    /// Every node the `selection` of snapshot `snapshot_id` reads.
    fn node_inputs(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
        selection: &BTreeSet<String>,
    ) -> impl Future<Output = Result<(ControlTransaction, BTreeSet<String>), ControlError>> + Send;
    /// The platform event, by type and payload, that member `request` of group run `group` passed over version `skip`, starting on `generation`.
    fn version_skipped(
        request: &Self::Request,
        group: (Uuid, i64),
        skip: &crate::run_core::runs::models::SkippedVersion,
    ) -> (&'static str, serde_json::Value);
    /// The platform event, by type and payload, that a launcher couldn't launch run `request` under `claim_id`, with its `code`.
    fn launch_failed(
        request: &Self::ChangeRequest,
        claim_id: Uuid,
        code: &str,
    ) -> (&'static str, serde_json::Value);
    /// Record that run `request` ended with `outcome` without succeeding, for alerts and Recall.
    fn run_failed<'a>(
        transaction: ControlTransaction,
        ended: (
            &'a Self::ChangeRequest,
            dagnet_server::runs::models::RunOutcome,
        ),
        origin: Option<&'a str>,
    ) -> HookFuture<'a, ControlTransaction>;
    /// The `[retry]` policy of job `job_key` in snapshot `snapshot_id`, or of the group of that name when `groups` and no job has it; an error when the snapshot's declarations can't be read.
    fn failure_policy(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
        job_key: &str,
        groups: bool,
    ) -> impl Future<Output = Result<(ControlTransaction, FailurePolicy), ControlError>> + Send;
    /// The nodes a rerun of `nodes` of run `source` builds and writes.
    fn rerun_scope(
        transaction: ControlTransaction,
        source: &Self::Request,
        nodes: &BTreeSet<String>,
    ) -> impl Future<Output = Result<(ControlTransaction, NodeScope), ControlError>> + Send;
    /// The request of `rerun`, frozen from its source run for the person or scheduler in `context`.
    fn frozen_rerun(
        transaction: ControlTransaction,
        context: &dagnet_auth::credentials::models::AuditContext,
        rerun: &dagnet_server::runs::models::RerunRequest,
    ) -> impl Future<Output = Result<(ControlTransaction, Self::Request), ControlError>> + Send;
    /// The request of automatic retry `retry_id` of `nodes` of run `source_run_id`, for `reason`.
    fn frozen_retry(
        transaction: ControlTransaction,
        ids: (Uuid, Uuid),
        retry: (&BTreeSet<String>, String),
    ) -> impl Future<Output = Result<(ControlTransaction, Self::Request), ControlError>> + Send;
    /// Queue `request`, and a group's members after it.
    fn queue_run(
        transaction: ControlTransaction,
        request: &Self::Request,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    /// The nodes of `source` downstream of its failed node `failed`, and the other selected nodes they read.
    fn retry_reads(
        store: &dagnet_store::store::models::ControlStore,
        source: &Self::Request,
        failed: &str,
    ) -> impl Future<Output = Result<(BTreeSet<String>, BTreeSet<String>), ControlError>> + Send;
    /// The `open` nodes of snapshot `snapshot_id` that the `failed` ones block.
    fn blocked_nodes(
        store: &dagnet_store::store::models::ControlStore,
        snapshot_id: Uuid,
        nodes: (&BTreeSet<String>, &BTreeSet<String>),
    ) -> impl Future<Output = Result<BTreeSet<String>, ControlError>> + Send;
    /// Authorize the person in `credentials` to take `action` on run `request`: the context their audit records.
    fn authorize_run(
        transaction: ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        run: (&Self::Request, crate::run_core::runs::models::RunAction),
    ) -> impl Future<
        Output = Result<
            (
                ControlTransaction,
                dagnet_auth::credentials::models::AuditContext,
            ),
            ControlError,
        >,
    > + Send;
    /// Authorize the person in `credentials` to take `action` on every run of `requests`, which are in target order; the first refusal is audited.
    fn authorize_runs(
        transaction: ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        runs: (&[Self::Request], crate::run_core::runs::models::RunAction),
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    /// Authorize the person in `credentials` to cancel run `run_id`: the context their audit records.
    fn authorize_run_cancel(
        transaction: ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        run_id: Uuid,
    ) -> impl Future<
        Output = Result<
            (
                ControlTransaction,
                dagnet_auth::credentials::models::AuditContext,
            ),
            ControlError,
        >,
    > + Send;
    /// Authorize the person in `credentials` to take `action` on some run, for a request whose run doesn't exist.
    fn authorize_action(
        transaction: ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        action: crate::run_core::runs::models::RunAction,
    ) -> impl Future<Output = Result<ControlTransaction, ControlError>> + Send;
    /// The next attempt `run_id` of member `latest`, its attempt `attempt`, of the nodes it builds and writes, requested by `requested_by` or else by whoever requested `latest`.
    fn next_attempt(
        latest: &Self::Request,
        ids: (Uuid, u8),
        scope: NodeScope,
        requested_by: Option<&str>,
    ) -> Self::Request;
    /// Add `built` nodes writing `writes` of `source` to its queued automatic retry `queued`.
    fn widen_retry(
        queued: &mut Self::Request,
        source: &Self::Request,
        added: (&BTreeSet<String>, BTreeSet<String>),
    );
    /// Narrow queued automatic retry `retry` to the nodes it builds and writes.
    fn narrow_retry(retry: &mut Self::Request, scope: (BTreeSet<String>, BTreeSet<String>));
    /// Member `source`'s automatic retry `retry_id`, its attempt `attempt`, of the nodes it builds and writes, under `retry`.
    fn member_retry(
        source: &Self::Request,
        ids: (Uuid, u8),
        scope: (BTreeSet<String>, BTreeSet<String>),
        retry: crate::run_core::runs::models::RunRetry,
    ) -> Self::Request;
    /// The document kinds a snapshot's declarations are stored as.
    const DEFINITION_DOCUMENTS: &'static [&'static str];
    /// The declarations snapshot `snapshot_id` froze, from its definition document rows.
    fn decode_definitions(
        snapshot_id: Uuid,
        rows: Vec<dagnet_store::store::types::Row>,
    ) -> impl Future<Output = Result<Self::Definitions, ControlError>> + Send;
    /// Write one line to the server's log.
    fn log(line: &str);
    /// The declarations snapshot `snapshot_id` froze.
    fn definitions(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
    ) -> impl Future<Output = Result<(ControlTransaction, Self::Definitions), ControlError>> + Send;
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
    fn location_id(&self) -> Uuid;
    /// The job the run runs, when it runs one.
    fn job_key(&self) -> Option<&str>;
    /// The group run a member belongs to.
    fn parent_run_id(&self) -> Option<Uuid>;
    /// Which attempt of its job a group member is.
    fn member_attempt(&self) -> Option<u8>;
    /// The automatic retry the run is, when it is one.
    fn retry(&self) -> Option<crate::run_core::runs::models::RunRetry>;
    fn set_retry(&mut self, retry: Option<crate::run_core::runs::models::RunRetry>);
    fn set_snapshot_id(&mut self, snapshot_id: Uuid);
    fn set_selection(&mut self, selection: BTreeSet<String>);
    fn set_scope(&mut self, scope: NodeScope);
    /// Who asked for the run.
    fn requested_by(&self) -> &str;
    fn set_requested_by(&mut self, requested_by: String);
    fn kind(&self) -> crate::run_core::runs::models::RunKind;
    fn priority(&self) -> i64;
    /// The first run of the chain of reruns this one belongs to.
    fn chain_run_id(&self) -> Option<Uuid>;
    /// The run this one reruns.
    fn rerun_of_run_id(&self) -> Option<Uuid>;
    fn origin(&self) -> crate::run_core::runs::models::RunOrigin;
    /// The inputs the run reads that an earlier member built on an older version and have changed since.
    fn stale_reads(&self) -> &[crate::run_core::runs::models::StaleRead];
    fn set_stale_reads(&mut self, reads: Vec<crate::run_core::runs::models::StaleRead>);
    /// The request as its queued row stores it, with `pending` nodes and the `stored` request.
    fn queued_run(
        &self,
        pending: usize,
        stored: serde_json::Value,
    ) -> dagnet_server::runs::models::QueuedRun<'_>;
}

/// A queued member that ends skipped, with the job it depends on that ended without success, the root cause first.
pub(crate) type MemberSkip<'a, R> = (&'a R, dagnet_server::groups::models::JobGroupMember<'a>);
