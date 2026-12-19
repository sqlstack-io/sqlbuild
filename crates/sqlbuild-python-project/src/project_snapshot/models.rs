//! Public records of project snapshot.

use crate::compiled_project::constants::AUDIT_KEY_PREFIX;
use crate::compiled_project::constants::FAILED_STATUS;
use crate::compiled_project::constants::NO_CHANGE_REASON;
use crate::compiled_project::constants::PROGRESS_INTERVAL;
use crate::compiled_project::constants::SKIP_ACTION;
use crate::compiled_project::constants::SOFT_SKIP_MODE;
use crate::compiled_project::constants::SQL_TEST_KEY_PREFIX;
use crate::compiled_project::constants::UNCHANGED_REASON;
use crate::native_host::main::write_stderr_line::write_stderr_line;
use crate::native_host::models::{DeferredCost, LostStatements};
use crate::project_snapshot::_helpers::snapshot::exception_types::ControlServerLost;
use crate::project_snapshot::_helpers::snapshot::recorded_failures::recorded_failure;
use crate::project_snapshot::_helpers::snapshot::snapshot_execution::is_function;
use crate::project_snapshot::_helpers::snapshot::snapshot_execution::poisoned;
use crate::project_snapshot::_helpers::snapshot::snapshot_execution::severity;
use crate::project_snapshot::_helpers::snapshot::snapshot_execution::worst_per_check;
use crate::project_snapshot::_helpers::snapshot::snapshot_logs::{
    node_log_changes, sink_deliveries, upload_loss,
};
use crate::project_snapshot::_helpers::snapshot::snapshot_planner_inputs::planner_inputs_document;
use crate::project_snapshot::_helpers::snapshot::snapshot_worker::WorkerOwner;
use crate::project_snapshot::_helpers::snapshot::snapshot_worker::unavailable;
use crate::project_snapshot::_helpers::snapshot::unplanned_held_back::unplanned_held_back;
use crate::project_snapshot::types::NodeKeys;
use pyo3::exceptions::PyKeyboardInterrupt;
use pyo3::exceptions::PyRuntimeError;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::Bound;
use pyo3::prelude::Py;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyAnyMethods;
use pyo3::prelude::PyRef;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use pyo3::pyclass;
use pyo3::pymethods;
use pyo3::types::PyStringMethods;
use sqlbuild_core::execution_graph::main::skip_reason::skip_reason;
use sqlbuild_core::execution_graph::models::SkipCause;
use sqlbuild_core::models::ResourceKind;
use sqlbuild_core::redaction::main::bounded_warnings::bounded_warnings;
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use sqlbuild_host::models::LifeCycleEvent;
use sqlbuild_host::models::SqlTestOutcome;
use sqlbuild_host::types::ResultEnum;
use sqlbuild_orchestration::api::errors::ClientError;
use sqlbuild_orchestration::group_outcomes::models::HeldBackKind;
use sqlbuild_orchestration::group_outcomes::models::HeldBackNode;
use sqlbuild_orchestration::group_outcomes::models::UpstreamOutcome;
use sqlbuild_orchestration::lost_runs::models::Takeover;
use sqlbuild_orchestration::run_output::constants::UPLOAD_CLOSE_BUDGET;
use sqlbuild_orchestration::run_output::main::finish_output_upload::finish_output_upload;
use sqlbuild_orchestration::run_output::main::start_output_upload::start_output_upload;
use sqlbuild_orchestration::run_output::models::NodeLogSender;
use sqlbuild_orchestration::run_output::types::NodeLogReport;
use sqlbuild_orchestration::runs::constants::EXTERNAL_WORK_ERROR_CODE;
use sqlbuild_orchestration::runs::constants::LOST_RUN_STATEMENTS_ERROR_CODE;
use sqlbuild_orchestration::runs::constants::WAREHOUSE_DEADLINE_KEY;
use sqlbuild_orchestration::runs::constants::WAREHOUSE_USER_KEY;
use sqlbuild_orchestration::runs::main::execution::intended_roots::intended_roots;
use sqlbuild_orchestration::runs::main::execution::run_verdict::run_verdict;
use sqlbuild_orchestration::runs::models::NodeAction;
use sqlbuild_orchestration::runs::models::NodeLogLevel;
use sqlbuild_orchestration::runs::models::NodeOutcome;
use sqlbuild_orchestration::runs::models::RunChange;
use sqlbuild_orchestration::runs::models::RunChangeRequest;
use sqlbuild_orchestration::runs::models::RunCommand;
use sqlbuild_orchestration::runs::models::RunExecution;
use sqlbuild_orchestration::runs::models::RunOrigin;
use sqlbuild_orchestration::runs::models::RunOutcome;
use sqlbuild_orchestration::runs::models::RunReasonCode;
use sqlbuild_orchestration::snapshots::main::publication::publish_remote_snapshot::publish_remote_snapshot;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use sqlbuild_orchestration::snapshots::models::SnapshotRecord;
use sqlbuild_orchestration::worker::errors::WorkerError;
use sqlbuild_orchestration::worker::main::connect_worker::connect_worker;
use sqlbuild_orchestration::worker::main::open_outbox::open_outbox;
use sqlbuild_orchestration::worker::main::start_worker::start_worker;
use sqlbuild_python_base::event_exporting::main::take_closed_export::take_closed_export;
use sqlbuild_python_base::invocation_phases::constants::MATCHED_PHASE;
use sqlbuild_python_base::invocation_phases::main::phase_since::phase_since;
use sqlbuild_python_base::invocation_phases::main::start_phase::start_phase;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;
use sqlbuild_python_base::native_host::types::ReadResult;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_state::runs::constants::FIRST_ATTEMPT;
use sqlbuild_state::runs::constants::SYSTEM_RETRY_USER;
use sqlbuild_state::runs::constants::SYSTEM_SCHEDULE_USER;
use sqlbuild_state::runs::constants::SYSTEM_SENSOR_USER;
use sqlbuild_state::runs::models::ServerRun;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::time::Instant;
use uuid::Uuid;

use crate::project_snapshot::constants::{GRANT_POLL, MISSING_SECRET_CODE};

/// A data-only publication; this object never contains adapters, connections or user callables.
#[pyclass(frozen, module = "sqlbuild._native")]
#[derive(Debug)]
pub struct NativeOrchestrationSnapshot {
    pub input: SnapshotInput,
}

impl NativeOrchestrationSnapshot {
    /// Native callers retain transport errors so they can report an uncertain acknowledgement.
    pub fn publication(
        &self,
        py: Python<'_>,
        server_url: &str,
        bearer: &str,
    ) -> PyResult<Result<SnapshotRecord, ClientError>> {
        py.detach(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
            let result = runtime.block_on(publish_remote_snapshot(server_url, bearer, &self.input));
            runtime.shutdown_timeout(std::time::Duration::from_secs(1));
            Ok(result)
        })
    }
}

#[pymethods]
impl NativeOrchestrationSnapshot {
    /// Serialize only at the public boundary; native transports can use the retained input.
    pub(crate) fn to_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.input))
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// The resources and jobs a plan over this snapshot selects from, as JSON.
    pub(crate) fn planner_inputs_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| {
            planner_inputs_document(&self.input).and_then(|document| {
                serde_json::to_string(&document).map_err(|error| error.to_string())
            })
        })
        .map_err(PyValueError::new_err)
    }

    /// Publish retained data without projecting it through Python, releasing the GIL during IO.
    pub(crate) fn publish(
        &self,
        py: Python<'_>,
        server_url: &str,
        bearer: &str,
    ) -> PyResult<String> {
        let record = self
            .publication(py, server_url, bearer)?
            .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
        py.detach(|| {
            serde_json::to_string(&record)
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))
        })
    }

    /// Retain the verified claim and its independent native heartbeat in the worker interpreter.
    pub(crate) fn start_worker(
        &self,
        py: Python<'_>,
        server_url: &str,
        bearer: &str,
        identity: (String, String),
    ) -> PyResult<NativeOrchestrationWorker> {
        NativeOrchestrationWorker::start(self, py, (server_url, bearer), identity)
    }
}

/// Rows a running node has written, unknown once a batch reports no count, and the last report sent.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowProgress {
    pub(crate) rows: Option<i64>,
    pub(crate) reported: Option<(Instant, i64)>,
}

/// A finished node's result as the worker reports it.
#[derive(Clone, Debug)]
pub(crate) struct Completion {
    pub(crate) outcome: NodeOutcome,
    pub(crate) rows_affected: Option<i64>,
    /// The rows a fully rebuilt table holds, where the warehouse's metadata count is exact.
    pub(crate) table_rows: Option<i64>,
    pub(crate) no_change_reason: Option<String>,
    pub(crate) error_code: Option<String>,
    pub(crate) error_message: Option<String>,
    /// Where a failed model failed, such as `staging` or `post_hook`.
    pub(crate) phase: Option<String>,
    /// The node whose outcome held this one back, as the build's verdict named it, such as `model:orders`.
    pub(crate) skipped_because_of: Option<String>,
    /// A skipped node skipped softly: kept what it last produced, or, for a load, is the root of what it holds back.
    pub(crate) soft_skip: bool,
    /// What the node warned of while it ran, such as a capped cursor window.
    pub(crate) warnings: Vec<String>,
}

impl Completion {
    pub(crate) const fn of(outcome: NodeOutcome) -> Self {
        Self {
            outcome,
            rows_affected: None,
            table_rows: None,
            no_change_reason: None,
            error_code: None,
            error_message: None,
            phase: None,
            skipped_because_of: None,
            soft_skip: false,
            warnings: Vec::new(),
        }
    }

    /// A failed node's reason: its key, phase and error code; its message needs `view.evidence`, so the run's reason never quotes it.
    fn failure(&self, key: &str) -> String {
        let place = self
            .phase
            .as_deref()
            .map_or_else(String::new, |phase| format!(" in {phase}"));
        let code = self
            .error_code
            .as_deref()
            .map_or_else(String::new, |code| format!(" ({code})"));
        format!("{key} failed{place}{code}")
    }

    /// A node that is up to date succeeds without building, saying why.
    pub(crate) fn unchanged() -> Self {
        Self {
            no_change_reason: Some(UNCHANGED_REASON.into()),
            ..Self::of(NodeOutcome::Success)
        }
    }
}

/// This transient owner records only acknowledged outcomes; durable lifecycle remains on the API.
#[derive(Debug)]
pub struct WorkerBuild {
    pub worker: Py<NativeOrchestrationWorker>,
    execution: RunExecution,
    /// Each finished node's outcome and the node it was skipped because of, as the run reported them.
    completed: Mutex<BTreeMap<String, (NodeOutcome, Option<String>)>>,
    checks: Mutex<BTreeMap<String, Option<NodeOutcome>>>,
    /// The snapshot's audits and SQL tests, each with the node keys it checks.
    attached: BTreeMap<String, Vec<String>>,
    /// Each SQL test with every node a failure of it blocks in a build: its expected, assertion and reference models and the functions it checks.
    blocked: BTreeMap<String, Vec<String>>,
    /// How many of each function's planned tests have still to report; a function is built before its tests run.
    untested: Mutex<BTreeMap<String, usize>>,
    /// A built function's result, held until its tests report so a failing one can fail it instead.
    held: Mutex<BTreeMap<String, Completion>>,
    /// The worst attached outcome of each node, for commands that only run tests or audits.
    checked: Mutex<BTreeMap<String, NodeOutcome>>,
    /// The command's own exit code once it returned, having run every check it planned, rather than being refused or raising; the run's end reports it, though the worker exits nonzero for any failed run.
    returned: Mutex<Option<i32>>,
    /// Why the worker refused the run before executing anything, reported as the run's status reason.
    refusal: Mutex<Option<String>>,
    /// Why the command failed outside any node and what its error advised, once it returned a failing exit code instead of raising.
    command_failure: Mutex<Option<(String, Option<String>)>>,
    /// Error-severity audit failures the build let through, reported before the run finishes.
    ignored_audit_failures: AtomicU32,
    /// The build's cost finalization, collected once the run has reported its outcome.
    deferred_cost: DeferredCost,
    /// Rows each running node has written so far, and when the worker last reported them.
    progress: Mutex<BTreeMap<String, RowProgress>>,
    /// The write claims this build has given up.
    released: Mutex<BTreeSet<String>>,
    /// The first node that failed in this run, with its phase and message, which names a failed run's reason.
    first_failure: Mutex<Option<String>>,
    /// The `ctx.log` lines running nodes log, sent in the background as they arrive.
    logs: NodeLogSender,
    /// A clone's or janitor's plan nodes, once reported; they replace the frozen selection as the run's nodes.
    planned: Mutex<Option<BTreeSet<String>>>,
    /// Stops a lost run's warehouse statements through the run's target.
    lost_statements: LostStatements,
    /// Each lost run this run took nodes over from, with why its statements couldn't be confirmed stopped; `None` once they were.
    taken_over: Mutex<BTreeMap<Uuid, Option<String>>>,
    /// Statements the run sent without its tag, after the warehouse rejected the tag.
    untagged_statements: AtomicU32,
    /// The highest untagged count the server has confirmed.
    untagged_confirmed: AtomicU32,
}

impl WorkerBuild {
    pub fn new(
        worker: &Bound<'_, NativeOrchestrationWorker>,
        (attached, blocked): (NodeKeys, NodeKeys),
    ) -> PyResult<Arc<Self>> {
        let reporter: Py<NativeOrchestrationWorker> = worker.clone().unbind();
        let state = Arc::new(Self {
            logs: NodeLogSender::new(Box::new(WorkerLogReport { worker: reporter })),
            execution: worker.get().execution(worker.py())?,
            worker: worker.clone().unbind(),
            completed: Mutex::default(),
            checks: Mutex::default(),
            attached,
            blocked,
            untested: Mutex::default(),
            held: Mutex::default(),
            checked: Mutex::default(),
            returned: Mutex::default(),
            ignored_audit_failures: AtomicU32::new(0),
            refusal: Mutex::default(),
            command_failure: Mutex::default(),
            deferred_cost: DeferredCost::default(),
            progress: Mutex::default(),
            released: Mutex::default(),
            first_failure: Mutex::default(),
            planned: Mutex::default(),
            lost_statements: LostStatements::default(),
            taken_over: Mutex::default(),
            untagged_statements: AtomicU32::new(0),
            untagged_confirmed: AtomicU32::new(0),
        });
        worker.get().with_owner(worker.py(), |owner| {
            start_output_upload(&owner.client, (owner.grace, owner.session.control_lost()))
                .map(drop)
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))
        })?;
        Ok(state)
    }

    pub fn command(&self) -> RunCommand {
        self.execution.claim.request.command
    }

    /// The server run this build executes.
    pub fn run_id(&self) -> uuid::Uuid {
        self.execution.claim.request.run_id
    }

    /// The first server run of this run's rerun chain; the run itself unless it reruns another.
    pub fn root_run_id(&self) -> uuid::Uuid {
        let request = &self.execution.claim.request;
        request.chain_run_id.unwrap_or(request.run_id)
    }

    /// What the runs table records of the server run this build executes.
    pub fn server_run(&self) -> ServerRun {
        let request = &self.execution.claim.request;
        let retry_of_run_id: Option<String> = request
            .retry
            .and(request.rerun_of_run_id)
            .map(|run_id| run_id.to_string());
        let sqlbuild_user: String = match (request.origin, request.retry) {
            (_, Some(_)) => SYSTEM_RETRY_USER.to_owned(),
            (RunOrigin::Schedule, None) => SYSTEM_SCHEDULE_USER.to_owned(),
            (RunOrigin::Sensor, None) => SYSTEM_SENSOR_USER.to_owned(),
            _ => request.requested_by.clone(),
        };
        ServerRun {
            orchestration_run_id: request.run_id.to_string(),
            sqlbuild_user,
            attempt: request
                .retry
                .map_or(FIRST_ATTEMPT, |retry| i64::from(retry.attempt) + 1),
            retry_of_run_id,
        }
    }

    /// Keep the build's cost finalization to collect after the run's outcome is published.
    pub fn defer_cost(&self, finalization: &Bound<'_, PyAny>) -> PyResult<()> {
        self.deferred_cost.defer(finalization)
    }

    /// The cost finalization the build deferred, once.
    pub fn take_deferred_cost(&self) -> PyResult<Option<Py<PyAny>>> {
        self.deferred_cost.take()
    }

    /// The build let `count` error-severity audit failures through.
    pub fn ignored_audit_failures(&self, count: i64) {
        self.ignored_audit_failures.store(
            u32::try_from(count.max(0)).unwrap_or(u32::MAX),
            Ordering::SeqCst,
        );
    }

    /// Test and audit runs execute only attached checks, so their nodes take the checks' outcome.
    fn checks_only(&self) -> bool {
        matches!(self.command(), RunCommand::Test | RunCommand::Audit)
    }

    /// Record that the command returned `exit_code` instead of being refused or raising.
    pub fn command_returned(&self, exit_code: i32) -> PyResult<()> {
        *self.returned.lock().map_err(|_| poisoned())? = Some(exit_code);
        Ok(())
    }

    /// Whether the run selects a node; a janitor finds its work as it goes, so always has some.
    pub fn has_work(&self) -> bool {
        self.command() == RunCommand::Janitor || !self.execution.claim.request.selection.is_empty()
    }

    /// The upstream members' nodes this run is told how they ended, which its plan counts as built so their readers are decided as one build decides them.
    #[must_use]
    pub fn seeded_keys(&self) -> BTreeSet<String> {
        let seeds = self.execution.upstream_outcomes.iter();
        seeds.map(|seed| seed.node_key.clone()).collect()
    }

    /// The nodes this run was frozen to build.
    #[must_use]
    pub fn selection(&self) -> &BTreeSet<String> {
        &self.execution.claim.request.selection
    }

    /// How the nodes of the group's upstream members ended, which this run's build decides its own nodes from.
    pub fn upstream_outcomes(&self) -> &[UpstreamOutcome] {
        &self.execution.upstream_outcomes
    }

    /// Report the run's nodes the build holds back because of how upstream members' nodes ended, once, before any of them finishes.
    pub fn nodes_held_back(&self, py: Python<'_>, held_back: Vec<HeldBackNode>) -> PyResult<()> {
        let mut held_back = held_back;
        held_back.retain(|node| self.in_run(&node.node_key).unwrap_or(false));
        if held_back.is_empty() {
            return Ok(());
        }
        self.worker.bind(py).get().change(
            py,
            "nodes-held-back",
            RunChange::NodesHeldBack { held_back },
        )
    }

    /// Skip each node of `snapshot` a run refused before it planned would have held back, naming its root as its build would; the nodes an upstream member's node holds back, rather than one of `failed`, are reported held back first.
    fn skip_held_back(
        &self,
        py: Python<'_>,
        snapshot: &NativeOrchestrationSnapshot,
        failed: &BTreeSet<String>,
    ) -> PyResult<()> {
        let upstream = (self.upstream_outcomes(), self.selection());
        let held: Vec<HeldBackNode> = unplanned_held_back(snapshot, upstream, failed);
        let skips: Vec<(String, String, String)> = held
            .iter()
            .map(|node| {
                let root: &str = &node.root.node_key;
                let cause: SkipCause = match node.root.kind {
                    HeldBackKind::Failure => SkipCause::Failed,
                    HeldBackKind::Skipped => SkipCause::NotRun,
                };
                (
                    node.node_key.clone(),
                    root.to_owned(),
                    skip_reason(root, cause),
                )
            })
            .collect();
        let by_members = held
            .into_iter()
            .filter(|node| !failed.contains(&node.root.node_key));
        self.nodes_held_back(py, by_members.collect())?;
        for (key, root, reason) in skips {
            self.complete(
                py,
                &key,
                Completion {
                    error_message: Some(reason),
                    skipped_because_of: Some(root),
                    ..Completion::of(NodeOutcome::Skipped)
                },
            )?;
        }
        Ok(())
    }

    /// Refuse the run for `reason` before it planned, skipping what its build would have held back as `skip_held_back` does.
    pub fn refuse_unplanned(
        &self,
        py: Python<'_>,
        snapshot: &NativeOrchestrationSnapshot,
        reason: &str,
    ) -> PyResult<()> {
        self.skip_held_back(py, snapshot, &BTreeSet::new())?;
        self.refuse(reason)
    }

    /// Record why the run is refused; the terminal report carries it as the run's status reason.
    pub fn refuse(&self, reason: &str) -> PyResult<()> {
        self.refusal
            .lock()
            .map_err(|_| poisoned())?
            .get_or_insert_with(|| reason.to_owned());
        Ok(())
    }

    /// Record why the command failed outside any node and what its error advised, redacted as warehouse error text and the message on one line, as a refusal's is; a failed run with no failed node reports them as its status reason and help.
    pub fn command_failed(&self, message: &str, help: Option<&str>) -> PyResult<()> {
        let message: String = redact_error_text(message)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        *self.command_failure.lock().map_err(|_| poisoned())? =
            Some((message, help.map(redact_error_text)));
        Ok(())
    }

    /// Fail the selected nodes whose providers are missing secrets, each with its `D012` message, before anything runs, and skip what they and upstream members hold back in `snapshot`; the terminal report carries `reason`.
    pub fn fail_missing_secrets(
        &self,
        py: Python<'_>,
        (snapshot, failures): (&NativeOrchestrationSnapshot, &[(String, String)]),
        reason: &str,
    ) -> PyResult<()> {
        for (key, message) in failures {
            self.complete(
                py,
                key,
                Completion {
                    error_code: Some(MISSING_SECRET_CODE.to_owned()),
                    error_message: Some(message.clone()),
                    ..Completion::of(NodeOutcome::Failed)
                },
            )?;
        }
        let failed: BTreeSet<String> = failures.iter().map(|(key, _)| key.clone()).collect();
        self.skip_held_back(py, snapshot, &failed)?;
        self.refuse(reason)
    }

    pub fn check_cancelled(&self, py: Python<'_>) -> PyResult<()> {
        if self.worker.bind(py).get().cancel_requested(py) {
            return Err(PyKeyboardInterrupt::new_err("run cancellation requested"));
        }
        Ok(())
    }

    /// For a run that writes, record the warehouse user its target of the project `inputs` describe in `project_dir` connects as, which a run taking over its nodes stops its statements under; lost runs' statements are stopped through the same target.
    pub fn record_warehouse_user(
        &self,
        py: Python<'_>,
        inputs: (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
        project_dir: &std::path::Path,
    ) -> PyResult<()> {
        let request = &self.execution.claim.request;
        if request.write_set.is_empty() {
            return Ok(());
        }
        let started = self
            .lost_statements
            .start(inputs, (project_dir, &request.target))?;
        let Some(user) = started else {
            return Ok(());
        };
        self.worker
            .bind(py)
            .get()
            .change(py, WAREHOUSE_USER_KEY, RunChange::WarehouseUser { user })
    }

    /// For a run that writes, where the warehouse itself stops every statement at the build's `max_duration`, record that deadline: `max_duration_seconds` from now, called once the build's own deadline has started, so never before it.
    pub fn record_warehouse_deadline(
        &self,
        py: Python<'_>,
        (max_duration_seconds, enforced): (Option<i64>, bool),
    ) -> PyResult<()> {
        if !enforced || self.execution.claim.request.write_set.is_empty() {
            return Ok(());
        }
        let Some(at) = max_duration_seconds
            .and_then(chrono::TimeDelta::try_seconds)
            .and_then(|limit| chrono::Utc::now().checked_add_signed(limit))
        else {
            return Ok(());
        };
        self.worker.bind(py).get().change(
            py,
            WAREHOUSE_DEADLINE_KEY,
            RunChange::WarehouseDeadline { at },
        )
    }

    /// The listener the run's invocation tag scope calls before a statement goes without its tag.
    pub fn untagged_listener<'py>(
        self: &Arc<Self>,
        py: Python<'py>,
    ) -> PyResult<Bound<'py, PyAny>> {
        Ok(Bound::new(py, UntaggedStatements::new(Arc::clone(self)))?.into_any())
    }

    /// Count a statement the run is about to send without its tag, confirming the count with the server before the statement goes until one is confirmed, then each time it doubles; a run taking over its nodes needs to know of any.
    pub fn untagged_statement_sent(&self, py: Python<'_>) -> PyResult<()> {
        let count: u32 = self.untagged_statements.fetch_add(1, Ordering::AcqRel) + 1;
        if !count.is_power_of_two() && self.untagged_confirmed.load(Ordering::Acquire) > 0 {
            return Ok(());
        }
        self.worker.bind(py).get().change(
            py,
            &format!("untagged-statements/{count}"),
            RunChange::UntaggedStatements { count },
        )?;
        self.untagged_confirmed.fetch_max(count, Ordering::AcqRel);
        Ok(())
    }

    /// Stop the statements of each lost run that may still write `key`, once per lost run, before this run writes it. When they can't be confirmed stopped, write it anyway once the block reached its age limit, recording that; before then, fail `key` with `R015`, saying when the block clears and how to clear it sooner, make that the run's reason, and raise, which stops the build.
    fn take_over(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        let takeovers: Vec<Takeover> = self
            .worker
            .bind(py)
            .get()
            .with_owner(py, |owner| Ok(owner.session.takeovers_of(key)))?;
        for takeover in takeovers {
            let known: Option<Option<String>> = self
                .taken_over
                .lock()
                .map_err(|_| poisoned())?
                .get(&takeover.run_id)
                .cloned();
            let unconfirmed: Option<String> = match known {
                Some(unconfirmed) => unconfirmed,
                None => {
                    let unconfirmed: Option<String> = self.lost_statements.cancel(py, &takeover)?;
                    self.taken_over
                        .lock()
                        .map_err(|_| poisoned())?
                        .insert(takeover.run_id, unconfirmed.clone());
                    unconfirmed
                }
            };
            if let Some(reason) = unconfirmed {
                let now = chrono::Utc::now();
                if now >= takeover.clears_at {
                    self.worker.bind(py).get().change(
                        py,
                        &format!("lost-run-block-cleared/{}", takeover.run_id),
                        RunChange::LostRunBlockCleared {
                            lost_run_id: takeover.run_id,
                            node_keys: takeover.node_keys.clone(),
                            cleared_at: now,
                        },
                    )?;
                    self.taken_over
                        .lock()
                        .map_err(|_| poisoned())?
                        .insert(takeover.run_id, None);
                    continue;
                }
                let message: String = format!(
                    "{key} wasn't written: run {lost} ended without its worker stopping its statements, which may still write it, and {reason}. \
                     The block clears at {clears}; to clear it sooner, check the warehouse, then run `sqb admin confirm-stopped {lost} --reason \"...\"` or use Confirm stopped on the run's page",
                    lost = takeover.run_id,
                    clears = takeover
                        .clears_at
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                );
                self.complete(
                    py,
                    key,
                    Completion {
                        error_code: Some(LOST_RUN_STATEMENTS_ERROR_CODE.to_owned()),
                        error_message: Some(message.clone()),
                        ..Completion::of(NodeOutcome::Failed)
                    },
                )?;
                self.refuse(&format!("{message} ({LOST_RUN_STATEMENTS_ERROR_CODE})"))?;
                return Err(PyRuntimeError::new_err(message));
            }
        }
        Ok(())
    }

    /// The nodes other runs held at the latest heartbeat.
    pub fn waiting_nodes(&self, py: Python<'_>) -> PyResult<BTreeSet<String>> {
        self.worker
            .bind(py)
            .get()
            .with_owner(py, |owner| Ok(owner.session.waiting_nodes()))
    }

    /// Pause, then ask the server which nodes are still held; a failed heartbeat retries on the next wait.
    pub fn await_grant(&self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| std::thread::sleep(GRANT_POLL));
        let _ = self.worker.bind(py).get().refresh_cancellation(py);
        self.check_cancelled(py)
    }

    /// The sources the run writes, which Python ingress may load before the build starts.
    pub fn write_set_sources(&self) -> BTreeSet<String> {
        self.execution
            .claim
            .request
            .write_set
            .iter()
            .filter(|key| key.starts_with("source:"))
            .cloned()
            .collect()
    }

    /// Wait until the run holds every node it froze, for a command that writes them in no order the run can follow.
    pub fn wait_for_write_set(&self, py: Python<'_>) -> PyResult<()> {
        self.wait_for_writes(py, &self.execution.claim.request.write_set)
    }

    /// Wait until the run holds each of `nodes`, for writes the build scheduler does not order.
    pub fn wait_for_writes(&self, py: Python<'_>, nodes: &BTreeSet<String>) -> PyResult<()> {
        while !self.waiting_nodes(py)?.is_disjoint(nodes) {
            self.await_grant(py)?;
        }
        Ok(())
    }

    /// Reject writers outside the frozen write set before any executor connection.
    pub fn enforce_writers(&self, py: Python<'_>, keys: &[String]) -> Result<(), pyo3::PyErr> {
        self.check_cancelled(py)?;
        match keys
            .iter()
            .find(|key| !self.execution.claim.request.write_set.contains(*key))
        {
            Some(key) => self.refuse_writer(key),
            None => Ok(()),
        }
    }

    /// Refuse the run because it plans to write `key`, outside its frozen write set, naming it in the run's status reason.
    fn refuse_writer(&self, key: &str) -> PyResult<()> {
        let message: String = format!("planned writer {key} is outside the frozen run write set");
        self.refuse(&format!("Couldn't run: {message} (E001); nothing ran"))?;
        Err(PyValueError::new_err(message))
    }

    /// Reject an implicitly expanded write set before any executor connection or schema change.
    pub fn enforce_plan_writers(&self, pipeline: &Bound<'_, PyAny>) -> Result<(), pyo3::PyErr> {
        self.check_cancelled(pipeline.py())?;
        let plan = field(pipeline, "plan_output")?;
        self.count_planned_tests(&plan)?;
        for collection in [
            "model_entries",
            "seed_entries",
            "function_entries",
            "source_load_entries",
        ] {
            for entry in field(&plan, collection)?.try_iter()? {
                let entry = entry?;
                let identity = field(&entry, "key")?;
                let kind = field(&identity, "resource_type")?
                    .str()?
                    .to_str()?
                    .to_owned();
                let key = format!("{kind}:{}", field(&identity, "name")?.str()?);
                if !self.execution.claim.request.write_set.contains(&key) {
                    return self.refuse_writer(&key);
                }
                if kind == ResourceKind::Model.as_str()
                    && field(&entry, "action")?.str()?.to_str()? == SKIP_ACTION
                {
                    let completion =
                        if field(&entry, "reason")?.str()?.to_str()? == NO_CHANGE_REASON {
                            Completion::unchanged()
                        } else {
                            Completion::of(NodeOutcome::Skipped)
                        };
                    self.complete(pipeline.py(), &key, completion)?;
                }
            }
        }
        Ok(())
    }

    /// Count each function's tests this build plans, so a built function waits only for tests that will report.
    fn count_planned_tests(&self, plan: &Bound<'_, PyAny>) -> PyResult<()> {
        let mut untested = self.untested.lock().map_err(|_| poisoned())?;
        for entry in field(plan, "test_entries")?.try_iter()? {
            let test = format!("{SQL_TEST_KEY_PREFIX}{}", field(&entry?, "name")?.str()?);
            for node in self.blocked.get(&test).into_iter().flatten() {
                if is_function(node) {
                    *untested.entry(node.clone()).or_default() += 1;
                }
            }
        }
        Ok(())
    }

    /// Nodes `build --changed` leaves unbuilt are up to date, as a planner `no_change` skip is.
    pub fn unchanged(&self, py: Python<'_>, keys: &[String]) -> PyResult<()> {
        for key in keys {
            self.complete(py, key, Completion::unchanged())?;
        }
        Ok(())
    }

    /// Nodes `build --changed` holds back wait for the job that refreshes them, with why.
    pub fn held_back(&self, py: Python<'_>, nodes: &[(String, String)]) -> PyResult<()> {
        for (key, why) in nodes {
            self.complete(
                py,
                key,
                Completion {
                    error_message: Some(format!("held back: {why}")),
                    ..Completion::of(NodeOutcome::Skipped)
                },
            )?;
        }
        Ok(())
    }

    /// A skip in a build names the failed node upstream of it; a test or audit run that raised skips what it never checked, with no cause. A node finishes once: a finished node returns early, and it is recorded before it is sent, so two threads finishing it at once send one finish.
    fn complete(&self, py: Python<'_>, key: &str, completion: Completion) -> PyResult<()> {
        if !self.in_run(key)?
            || self
                .completed
                .lock()
                .map_err(|_| poisoned())?
                .contains_key(key)
        {
            return Ok(());
        }
        let upstream = match completion.outcome {
            NodeOutcome::Skipped | NodeOutcome::NotRun => completion.skipped_because_of.clone(),
            _ => None,
        };
        let outcome = match (completion.outcome, &upstream) {
            (NodeOutcome::NotRun, Some(_)) => NodeOutcome::Skipped,
            (outcome, _) => outcome,
        };
        let skipped_because_of = upstream.filter(|_| outcome == NodeOutcome::Skipped);
        {
            let mut completed = self.completed.lock().map_err(|_| poisoned())?;
            if completed.contains_key(key) {
                return Ok(());
            }
            completed.insert(key.into(), (outcome, skipped_because_of.clone()));
        }
        if outcome == NodeOutcome::Failed {
            self.first_failure
                .lock()
                .map_err(|_| poisoned())?
                .get_or_insert_with(|| completion.failure(key));
        }
        self.worker.bind(py).get().change(
            py,
            &format!("node-finished/{key}"),
            RunChange::NodeFinished {
                node_key: key.into(),
                outcome,
                rows_affected: completion.rows_affected,
                table_rows: completion.table_rows,
                no_change_reason: completion.no_change_reason,
                error_code: completion.error_code,
                skipped_because_of: skipped_because_of.clone(),
                error_message: completion.error_message.as_deref().map(redact_error_text),
                phase: completion.phase.filter(|_| outcome == NodeOutcome::Failed),
                action: None,
                warnings: bounded_warnings(&completion.warnings),
                soft_skip: completion.soft_skip && outcome == NodeOutcome::Skipped,
            },
        )?;
        Ok(())
    }

    pub fn start(
        &self,
        py: Python<'_>,
        name: &str,
        resource_kind: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        self.check_cancelled(py)?;
        let kind = field(resource_kind, "value")?.extract::<String>()?;
        let kind = match kind.as_str() {
            "table" | "view" | "snapshot" | "custom" => "model",
            "loader" => "source",
            kind => kind,
        };
        self.start_key(py, &format!("{kind}:{name}"))
    }

    /// Report a selected node as started unless its outcome is final, such as a planner skip.
    pub fn start_key(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        self.check_cancelled(py)?;
        self.record_start(py, key)
    }

    /// `start_key` of the asset `name`.
    pub fn start_asset(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.start_key(py, &format!("asset:{name}"))
    }

    /// The asset `name` was running when the run was cancelled.
    pub fn cancel_asset(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.finish_key(py, &format!("asset:{name}"), NodeOutcome::Cancelled)
    }

    /// The asset `name` ended cancelled, but `note` says why external work it started may still be running: its cleanup failed or overran its grace.
    pub fn cancel_asset_unconfirmed(&self, py: Python<'_>, name: &str, note: &str) -> PyResult<()> {
        let mut completion = Completion::of(NodeOutcome::Cancelled);
        completion.error_code = Some(EXTERNAL_WORK_ERROR_CODE.into());
        completion.error_message = Some(format!("external work may still be running: {note}"));
        self.complete(py, &format!("asset:{name}"), completion)
    }

    /// The asset `name` is running its cancel callbacks and may take `grace_seconds` to stop; the supervisor waits that long, within the server's cap, before it kills the worker.
    pub fn asset_stopping(&self, py: Python<'_>, name: &str, grace_seconds: u32) -> PyResult<()> {
        let key: String = format!("asset:{name}");
        if !self.in_run(&key)? {
            return Ok(());
        }
        self.worker.bind(py).get().change(
            py,
            &format!("node-stopping/{key}"),
            RunChange::NodeStopping {
                node_key: key.clone(),
                grace_seconds,
            },
        )
    }

    /// `start_key` without the cancellation check; a node outside the frozen selection, such as a managed source a build loads for the models it selects, is not one of the run's nodes, though a lost run may still be writing it.
    fn record_start(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        if self
            .completed
            .lock()
            .map_err(|_| poisoned())?
            .contains_key(key)
        {
            return Ok(());
        }
        self.take_over(py, key)?;
        if self.in_run(key)? {
            self.worker.bind(py).get().change(
                py,
                &format!("node-started/{key}"),
                RunChange::NodeStarted {
                    node_key: key.into(),
                },
            )?;
        }
        Ok(())
    }

    /// A clone's or janitor's plan is ready: its nodes become the run's, before any of them starts.
    pub fn planned(&self, py: Python<'_>, node_keys: BTreeSet<String>) -> PyResult<()> {
        self.worker.bind(py).get().change(
            py,
            "planned",
            RunChange::Planned {
                node_keys: node_keys.clone(),
            },
        )?;
        *self.planned.lock().map_err(|_| poisoned())? = Some(node_keys);
        Ok(())
    }

    /// Whether `key` is one of the run's nodes: its plan's once reported, else its frozen selection's.
    fn in_run(&self, key: &str) -> PyResult<bool> {
        Ok(match &*self.planned.lock().map_err(|_| poisoned())? {
            Some(planned) => planned.contains(key),
            None => self.selects_node(key),
        })
    }

    /// Whether the frozen selection holds `key` as a node; a selected audit is not one, as its check facts record it.
    fn selects_node(&self, key: &str) -> bool {
        !key.starts_with(AUDIT_KEY_PREFIX) && self.execution.claim.request.selection.contains(key)
    }

    /// The run's nodes: its plan's once reported, else its frozen selection's.
    fn run_nodes(&self) -> PyResult<BTreeSet<String>> {
        Ok(self
            .planned
            .lock()
            .map_err(|_| poisoned())?
            .clone()
            .unwrap_or_else(|| {
                self.execution
                    .claim
                    .request
                    .selection
                    .iter()
                    .filter(|key| self.selects_node(key))
                    .cloned()
                    .collect()
            }))
    }

    /// A clone or janitor item started on one of the clone's or janitor's connections; a late cancel stops the command, not the report.
    pub fn start_action(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        self.record_start(py, key)
    }

    /// A clone or janitor item finished, with what it did; every item is one of its plan's nodes.
    pub fn finish_action(
        &self,
        py: Python<'_>,
        key: &str,
        (outcome, action): (NodeOutcome, NodeAction),
        error_message: Option<&str>,
    ) -> PyResult<()> {
        if !self.in_run(key)? {
            return Err(PyValueError::new_err(format!(
                "{key} finished but is not one of the run's nodes"
            )));
        }
        if self
            .completed
            .lock()
            .map_err(|_| poisoned())?
            .insert(key.into(), (outcome, None))
            .is_some()
        {
            return Ok(());
        }
        self.worker.bind(py).get().change(
            py,
            &format!("node-finished/{key}"),
            RunChange::NodeFinished {
                node_key: key.into(),
                outcome,
                rows_affected: None,
                table_rows: None,
                no_change_reason: None,
                error_code: None,
                skipped_because_of: None,
                error_message: error_message.map(redact_error_text),
                phase: None,
                action: Some(action),
                warnings: Vec::new(),
                soft_skip: false,
            },
        )
    }

    /// Report a selected node's outcome when the command reports no executor result for it.
    pub fn finish_key(&self, py: Python<'_>, key: &str, outcome: NodeOutcome) -> PyResult<()> {
        self.complete(py, key, Completion::of(outcome))
    }

    /// A test or audit the snapshot records has started; a selected SQL test reports as a node, a selected audit as a check.
    pub fn start_attached(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        self.check_cancelled(py)?;
        self.record_attached_start(py, key)
    }

    /// `start_attached` without the cancellation check.
    fn record_attached_start(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        let Some(nodes) = self.attached.get(key) else {
            return Ok(());
        };
        if self.selects_node(key) {
            return self.record_start(py, key);
        }
        if self
            .checks
            .lock()
            .map_err(|_| poisoned())?
            .contains_key(key)
        {
            return Ok(());
        }
        self.worker.bind(py).get().change(
            py,
            &format!("check-started/{key}"),
            RunChange::CheckStarted {
                node_key: key.into(),
            },
        )?;
        self.checks
            .lock()
            .map_err(|_| poisoned())?
            .insert(key.into(), None);
        if self.checks_only() {
            for node in nodes {
                self.record_start(py, node)?;
            }
        }
        Ok(())
    }

    /// Whether the snapshot records `key` as a check, so its result is reported.
    #[must_use]
    pub fn records_check(&self, key: &str) -> bool {
        self.attached.contains_key(key)
    }

    /// A test or audit finished; a check the snapshot does not record is not reported.
    pub fn finish_attached(&self, py: Python<'_>, key: &str, outcome: NodeOutcome) -> PyResult<()> {
        if !matches!(outcome, NodeOutcome::Skipped | NodeOutcome::NotRun)
            && self.attached.contains_key(key)
        {
            self.check_cancelled(py)?;
        }
        self.report_attached(py, key, outcome)
    }

    /// Report each check in `checks` once, with the worst of its outcomes: a microbatch or `delta_and_final` audit has one result per batch or phase under one check, and a check is finished only once. A check is skipped or not run only if every one of its results is.
    pub fn report_checks(
        &self,
        py: Python<'_>,
        checks: Vec<(String, NodeOutcome)>,
    ) -> PyResult<()> {
        for (key, outcome) in worst_per_check(checks) {
            self.report_attached(py, &key, outcome)?;
        }
        Ok(())
    }

    /// `finish_attached` without the cancellation check, for a build reporting its checks as it finishes, which a late cancel must not interrupt.
    pub fn report_attached(&self, py: Python<'_>, key: &str, outcome: NodeOutcome) -> PyResult<()> {
        let Some(nodes) = self.attached.get(key) else {
            return Ok(());
        };
        if !matches!(outcome, NodeOutcome::Skipped | NodeOutcome::NotRun) {
            self.record_attached_start(py, key)?;
        }
        let outcome = if outcome == NodeOutcome::Failed
            && self.worker.bind(py).get().refresh_cancellation(py)?
        {
            NodeOutcome::Cancelled
        } else {
            outcome
        };
        if self.selects_node(key) {
            self.complete(py, key, Completion::of(outcome))?;
        } else {
            self.finish_check(py, key, outcome)?;
        }
        if matches!(outcome, NodeOutcome::Skipped | NodeOutcome::NotRun) {
            return Ok(());
        }
        let mut checked = self.checked.lock().map_err(|_| poisoned())?;
        for node in nodes {
            let worst = checked.get(node).map_or(outcome, |previous| {
                if severity(outcome) > severity(*previous) {
                    outcome
                } else {
                    *previous
                }
            });
            checked.insert(node.clone(), worst);
        }
        Ok(())
    }

    /// A selected SQL test completes itself; a failing one, found by its compiled name such as `parent [case]`, fails the nodes it blocks; each test that reports releases a function waiting on its tests.
    fn finished_test(&self, result: &Bound<'_, PyAny>) -> PyResult<()> {
        let py = result.py();
        let outcome: String = field(result, "outcome")?.str()?.extract()?;
        let passed = SqlTestOutcome::from_value(&outcome) == Some(SqlTestOutcome::Pass);
        let cancelled = !passed && self.worker.bind(py).get().refresh_cancellation(py)?;
        let name: String = field(result, "test_name")?.extract()?;
        let key = format!("{SQL_TEST_KEY_PREFIX}{name}");
        let (error, _, message) = if passed {
            (None, None, None)
        } else {
            recorded_failure(result, &key)?
        };
        let node = match (passed, cancelled) {
            (true, _) => NodeOutcome::Success,
            (false, true) => NodeOutcome::Cancelled,
            (false, false) => NodeOutcome::Failed,
        };
        let completion_of = |outcome| Completion {
            error_code: error.clone(),
            error_message: message.clone(),
            ..Completion::of(outcome)
        };
        self.complete(py, &key, completion_of(node))?;
        if !passed && !cancelled {
            for model in self.blocked.get(&key).into_iter().flatten() {
                self.complete(py, model, completion_of(NodeOutcome::Failed))?;
            }
        }
        self.release_tested(py, &key)
    }

    /// Count `test` as reported for each function it checks, and publish a held function once none of its tests is left.
    fn release_tested(&self, py: Python<'_>, test: &str) -> PyResult<()> {
        let mut released: Vec<(String, Completion)> = Vec::new();
        {
            let mut untested = self.untested.lock().map_err(|_| poisoned())?;
            let mut held = self.held.lock().map_err(|_| poisoned())?;
            for node in self.blocked.get(test).into_iter().flatten() {
                let Some(remaining) = untested.get_mut(node) else {
                    continue;
                };
                *remaining = remaining.saturating_sub(1);
                if *remaining == 0
                    && let Some(completion) = held.remove(node)
                {
                    released.push((node.clone(), completion));
                }
            }
        }
        for (node, completion) in released {
            self.complete(py, &node, completion)?;
        }
        Ok(())
    }

    /// Publish a node's result, or hold a built function's while its tests have still to report.
    fn complete_or_hold(&self, py: Python<'_>, key: &str, completion: Completion) -> PyResult<()> {
        let waiting = !self.checks_only()
            && matches!(completion.outcome, NodeOutcome::Success | NodeOutcome::Warn)
            && self
                .untested
                .lock()
                .map_err(|_| poisoned())?
                .get(key)
                .is_some_and(|remaining| *remaining > 0);
        if waiting {
            self.held
                .lock()
                .map_err(|_| poisoned())?
                .insert(key.into(), completion);
            return Ok(());
        }
        self.complete(py, key, completion)
    }

    /// Add a finished batch's rows to a node's progress; a batch with no row count leaves its total unknown.
    pub fn batch_rows(&self, py: Python<'_>, key: &str, rows: Option<i64>) -> PyResult<()> {
        let total = {
            let mut progress = self.progress.lock().map_err(|_| poisoned())?;
            let node = progress.entry(key.into()).or_insert(RowProgress {
                rows: Some(0),
                reported: None,
            });
            node.rows = node.rows.zip(rows).map(|(total, batch)| total + batch);
            node.rows
        };
        match total {
            Some(total) => self.rows_written(py, key, total),
            None => Ok(()),
        }
    }

    /// Report the rows a running node has written so far, at most once every few seconds per node.
    pub fn rows_written(&self, py: Python<'_>, key: &str, total: i64) -> PyResult<()> {
        if !self.execution.claim.request.selection.contains(key) {
            return Ok(());
        }
        let due = {
            let mut progress = self.progress.lock().map_err(|_| poisoned())?;
            let node = progress.entry(key.into()).or_insert(RowProgress {
                rows: Some(total),
                reported: None,
            });
            node.rows = Some(total);
            let due = node
                .reported
                .is_none_or(|(at, rows)| rows != total && at.elapsed() >= PROGRESS_INTERVAL);
            if due {
                node.reported = Some((Instant::now(), total));
            }
            due
        };
        if !due {
            return Ok(());
        }
        self.worker.bind(py).get().change(
            py,
            &format!("node-progress/{key}/{total}"),
            RunChange::NodeProgress {
                node_key: key.into(),
                rows_so_far: total,
            },
        )
    }

    /// Queue a line the running asset `name` logged with `ctx.log`; a background thread sends it.
    pub fn asset_log(&self, name: &str, (level, message): (NodeLogLevel, &str)) {
        let key: String = format!("asset:{name}");
        if self.execution.claim.request.selection.contains(&key) {
            self.logs.push(&key, (level, message));
        }
    }

    /// Existing native progress callbacks publish selected-node evidence without Python relays; a held-back node names the verdict's root only when the run's facts can hold it, and a failed node outside the selection is kept as the cause the nodes it held back name.
    pub fn completed(&self, result: &Bound<'_, PyAny>, key: &str) -> PyResult<()> {
        if key.starts_with(SQL_TEST_KEY_PREFIX) {
            return self.finished_test(result);
        }
        if self.execution.claim.request.selection.contains(key) {
            let status: String = field(result, "status")?.str()?.extract()?;
            let build_stopped: bool = match result.getattr_opt("build_stopped")? {
                Some(value) => value.is_truthy()?,
                None => false,
            };
            let outcome = match status.as_str() {
                "success" => {
                    if result.hasattr("warning_messages")?
                        && field(result, "warning_messages")?.is_truthy()?
                    {
                        NodeOutcome::Warn
                    } else {
                        NodeOutcome::Success
                    }
                }
                FAILED_STATUS => {
                    if self
                        .worker
                        .bind(result.py())
                        .get()
                        .refresh_cancellation(result.py())?
                    {
                        NodeOutcome::Cancelled
                    } else {
                        NodeOutcome::Failed
                    }
                }
                "skipped" if build_stopped => NodeOutcome::NotRun,
                "skipped" => NodeOutcome::Skipped,
                _ => {
                    return Err(PyValueError::new_err(format!(
                        "unsupported worker node outcome {status}"
                    )));
                }
            };
            let rows_affected = match result.getattr_opt("rows_affected")? {
                Some(value) => value.extract()?,
                None => None,
            };
            let table_rows = match result.getattr_opt("table_rows")? {
                Some(value) => value.extract()?,
                None => None,
            };
            let skip_mode: Option<String> = match result.getattr_opt("skip_mode")? {
                Some(value) if !value.is_none() => Some(value.str()?.extract()?),
                _ => None,
            };
            let skipped_because_of: Option<String> =
                match result.getattr_opt("skipped_because_of")? {
                    Some(value) => value.extract()?,
                    None => None,
                };
            let warnings: Vec<String> = match result.getattr_opt("warning_messages")? {
                Some(value) if !value.is_none() => value.extract()?,
                _ => Vec::new(),
            };
            let (error, phase, message) = if status == FAILED_STATUS {
                recorded_failure(result, key)?
            } else {
                let error: Option<String> = match result.getattr_opt("error_code")? {
                    Some(value) => value.extract()?,
                    None => None,
                };
                let said = |name: &str| -> PyResult<Option<String>> {
                    match result.getattr_opt(name)? {
                        Some(value) => value.extract(),
                        None => Ok(None),
                    }
                };
                let message: Option<String> = match said("error_message")? {
                    None if matches!(outcome, NodeOutcome::Skipped | NodeOutcome::NotRun) => {
                        said("skip_reason")?
                    }
                    message => message,
                };
                (error, None, message)
            };
            let events: Vec<LifeCycleEvent> = match result.getattr_opt("lifecycle_events")? {
                Some(value) => Vec::<LifeCycleEvent>::read(&value)?,
                None => Vec::new(),
            };
            result.py().detach(|| self.logs.flush(key));
            for (event_key, change) in node_log_changes(key, &events) {
                if self.logs.was_sent(&event_key) {
                    continue;
                }
                self.worker
                    .bind(result.py())
                    .get()
                    .change(result.py(), &event_key, change)?;
                self.logs.mark_sent(&event_key);
            }
            self.complete_or_hold(
                result.py(),
                key,
                Completion {
                    rows_affected,
                    table_rows,
                    error_code: error,
                    error_message: message,
                    phase,
                    soft_skip: outcome == NodeOutcome::Skipped
                        && skip_mode.as_deref() == Some(SOFT_SKIP_MODE),
                    skipped_because_of: skipped_because_of
                        .filter(|_| outcome == NodeOutcome::Skipped),
                    warnings,
                    ..Completion::of(outcome)
                },
            )?;
        }
        Ok(())
    }

    pub fn start_check(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.check_cancelled(py)?;
        let key = format!("check:{name}");
        self.worker.bind(py).get().change(
            py,
            &format!("check-started/{key}"),
            RunChange::CheckStarted {
                node_key: key.clone(),
            },
        )?;
        self.checks
            .lock()
            .map_err(|_| poisoned())?
            .insert(key, None);
        Ok(())
    }

    /// A completion without our actual-execution start callback is a blocked check, not a failure.
    pub fn completed_check(&self, result: &Bound<'_, PyAny>) -> PyResult<()> {
        let name: String = field(result, "node_name")?.extract()?;
        let key = format!("check:{name}");
        let started = self
            .checks
            .lock()
            .map_err(|_| poisoned())?
            .contains_key(&key);
        let outcome = if !started {
            NodeOutcome::Skipped
        } else if field(result, "passed")?.is_truthy()? {
            NodeOutcome::Success
        } else if field(result, "warned")?.is_truthy()? {
            NodeOutcome::Warn
        } else if self
            .worker
            .bind(result.py())
            .get()
            .refresh_cancellation(result.py())?
        {
            NodeOutcome::Cancelled
        } else {
            NodeOutcome::Failed
        };
        self.finish_check(result.py(), &key, outcome)
    }

    fn finish_check(&self, py: Python<'_>, key: &str, outcome: NodeOutcome) -> PyResult<()> {
        self.worker.bind(py).get().change(
            py,
            &format!("check-finished/{key}"),
            RunChange::CheckFinished {
                node_key: key.into(),
                outcome,
            },
        )?;
        self.checks
            .lock()
            .map_err(|_| poisoned())?
            .insert(key.into(), Some(outcome));
        Ok(())
    }

    /// Never call unseen nodes successful unless the executor returned; a refused command proves only its failures.
    pub fn outcome(&self, py: Python<'_>, exit_code: i32) -> PyResult<RunOutcome> {
        let worker = self.worker.bind(py).get();
        let cancelled = worker.lost_control(py)?.is_none() && worker.refresh_cancellation(py)?;
        let checks_only = self.checks_only();
        if checks_only && !cancelled {
            let checked = self.checked.lock().map_err(|_| poisoned())?.clone();
            let returned = self.returned.lock().map_err(|_| poisoned())?.is_some();
            for key in &self.execution.claim.request.selection {
                let seen = checked.get(key).copied();
                let outcome = if returned {
                    Some(seen.unwrap_or(NodeOutcome::Success))
                } else {
                    seen.filter(|outcome| {
                        matches!(outcome, NodeOutcome::Failed | NodeOutcome::Cancelled)
                    })
                };
                if let Some(outcome) = outcome {
                    self.complete(py, key, Completion::of(outcome))?;
                }
            }
        }
        let held: Vec<(String, Completion)> =
            std::mem::take(&mut *self.held.lock().map_err(|_| poisoned())?)
                .into_iter()
                .collect();
        for (key, completion) in held {
            self.complete(py, &key, completion)?;
        }
        let returned = self.returned.lock().map_err(|_| poisoned())?.is_some();
        let loads_sources = matches!(self.command(), RunCommand::Build | RunCommand::Clone);
        let source_needs_no_run = |key: &str| loads_sources && key.starts_with("source:");
        for key in &self.run_nodes()? {
            let outcome = if cancelled {
                NodeOutcome::Cancelled
            } else if returned && source_needs_no_run(key) {
                NodeOutcome::Success
            } else {
                NodeOutcome::NotRun
            };
            self.complete(py, key, Completion::of(outcome))?;
        }
        let (verdict, _) = run_verdict(
            &*self.completed.lock().map_err(|_| poisoned())?,
            &intended_roots(&self.execution.upstream_outcomes),
        );
        let outcome = if cancelled {
            RunOutcome::Cancelled
        } else if exit_code != 0 {
            RunOutcome::Failed
        } else {
            verdict
        };
        Ok(outcome)
    }

    /// Why a run failed and what to do about it, never empty: its first failed node with its message, else the command's own failure with its help, else what the node facts name, else the command's exit code. A command that exited nonzero never names a node that didn't start as the cause: such a node stays in the verdict as a skip it never names, so what it held back still reads as held back by it.
    fn failure_reason(&self, exit_code: i32) -> PyResult<(String, Option<String>)> {
        if let Some(failure) = self.first_failure.lock().map_err(|_| poisoned())?.clone() {
            return Ok((failure, None));
        }
        if let Some(failure) = self.command_failure.lock().map_err(|_| poisoned())?.clone() {
            return Ok(failure);
        }
        let completed = self.completed.lock().map_err(|_| poisoned())?;
        let started: BTreeMap<String, (NodeOutcome, Option<String>)> = completed
            .iter()
            .map(|(key, (outcome, cause))| match outcome {
                NodeOutcome::NotRun if exit_code != 0 => {
                    (key.clone(), (NodeOutcome::Skipped, None))
                }
                _ => (key.clone(), (*outcome, cause.clone())),
            })
            .collect();
        let (_, reason) = run_verdict(&started, &intended_roots(&self.execution.upstream_outcomes));
        let reason = reason.unwrap_or_else(|| format!("the command exited with code {exit_code}"));
        Ok((reason, None))
    }

    /// Terminal publication follows executor teardown and the invocation's bounded Recall drain. `None` once the worker has lost its control server, after saying why on stderr: that is the run's failure.
    pub fn finish(&self, py: Python<'_>, exit_code: i32) -> PyResult<Option<RunOutcome>> {
        match self.publish_finish(py, exit_code) {
            Ok(outcome) => Ok(Some(outcome)),
            Err(error) if error.is_instance_of::<ControlServerLost>(py) => {
                let worker = self.worker.bind(py).get();
                if let Some(unrecorded) = py.detach(|| worker.report_refusal(i64::from(exit_code)))
                {
                    write_stderr_line(
                        py,
                        &format!("The run's failure wasn't recorded either: {unrecorded}\n"),
                    )?;
                }
                write_stderr_line(
                    py,
                    &format!(
                        "Run stopped: {}\nThis worker's output is kept on its host: in its stderr and the project's logs folder.\n",
                        error.value(py)
                    ),
                )?;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn publish_finish(&self, py: Python<'_>, exit_code: i32) -> PyResult<RunOutcome> {
        let outcome = self.outcome(py, exit_code)?;
        let unfinished: Vec<String> = self
            .checks
            .lock()
            .map_err(|_| poisoned())?
            .iter()
            .filter(|(_, outcome)| outcome.is_none())
            .map(|(key, _)| key.clone())
            .collect();
        for key in unfinished {
            self.finish_check(
                py,
                &key,
                if outcome == RunOutcome::Cancelled {
                    NodeOutcome::Cancelled
                } else {
                    NodeOutcome::Skipped
                },
            )?;
        }
        let refusal: Option<String> = self.refusal.lock().map_err(|_| poisoned())?.clone();
        let lost: Option<String> = (outcome == RunOutcome::Failed)
            .then(|| self.worker.bind(py).get().lost_control(py))
            .transpose()?
            .flatten();
        let node_failed: bool = self.first_failure.lock().map_err(|_| poisoned())?.is_some();
        let reason_code: Option<RunReasonCode> = match outcome {
            RunOutcome::Cancelled => Some(RunReasonCode::Cancelled),
            RunOutcome::Failed if refusal.is_some() => Some(RunReasonCode::RunRefused),
            RunOutcome::Failed if lost.is_some() => Some(RunReasonCode::ControlLost),
            RunOutcome::Failed if node_failed => Some(RunReasonCode::NodeFailed),
            RunOutcome::Failed => Some(RunReasonCode::CommandFailed),
            _ => None,
        };
        let (reason, help): (String, Option<String>) = match (refusal.or(lost), outcome) {
            (Some(reason), _) => (reason, None),
            (None, RunOutcome::Failed) => self.failure_reason(exit_code)?,
            (None, _) => (
                "worker executor completed and closed its connections".into(),
                None,
            ),
        };
        py.detach(|| self.logs.close());
        let summary = py.detach(|| finish_output_upload(UPLOAD_CLOSE_BUDGET));
        if let Some((message, change)) = summary.as_ref().and_then(upload_loss) {
            write_stderr_line(py, &format!("Run output: {message}\n"))?;
            drop(
                self.worker
                    .bind(py)
                    .get()
                    .change(py, "worker-output-loss", change),
            );
        }
        if let Some(change) = take_closed_export().and_then(sink_deliveries) {
            drop(
                self.worker
                    .bind(py)
                    .get()
                    .change(py, "worker-sink-deliveries", change),
            );
        }
        let returned: Option<i32> = *self.returned.lock().map_err(|_| poisoned())?;
        let ignored: u32 = self.ignored_audit_failures.load(Ordering::SeqCst);
        if ignored > 0 {
            self.worker.bind(py).get().change(
                py,
                "worker-audit-failures-ignored",
                RunChange::AuditFailuresIgnored { count: ignored },
            )?;
        }
        self.worker.bind(py).get().change(
            py,
            "worker-finished",
            RunChange::Finished {
                outcome,
                reason,
                reason_code,
                exit_code: Some(i64::from(returned.unwrap_or(exit_code))),
                help,
            },
        )?;
        Ok(outcome)
    }
}

/// A worker build's write claims: the nodes other runs still hold, and the ones it gives up.
#[pyclass(frozen, module = "sqlbuild._native")]
#[derive(Debug)]
pub struct WriteClaims {
    build: Arc<WorkerBuild>,
    /// Keep every claim until the run ends, for builds whose Python assets read nodes the scheduler can't see.
    hold: bool,
}

impl WriteClaims {
    pub fn new(build: Arc<WorkerBuild>, hold: bool) -> Self {
        Self { build, hold }
    }
}

#[pymethods]
impl WriteClaims {
    /// The nodes other runs held at the latest heartbeat.
    fn waiting(&self, py: Python<'_>) -> PyResult<BTreeSet<String>> {
        self.build.waiting_nodes(py)
    }

    /// Pause, then ask the server which nodes are still held.
    fn wait(&self, py: Python<'_>) -> PyResult<()> {
        self.build.await_grant(py)
    }

    /// Give up each of `node_keys` this run writes, once.
    fn release(&self, py: Python<'_>, node_keys: Vec<String>) -> PyResult<()> {
        if self.hold {
            return Ok(());
        }
        let writes = &self.build.execution.claim.request.write_set;
        let node_keys: BTreeSet<String> = {
            let mut released = self.build.released.lock().map_err(|_| poisoned())?;
            node_keys
                .into_iter()
                .filter(|key| writes.contains(key) && released.insert(key.clone()))
                .collect()
        };
        if node_keys.is_empty() {
            return Ok(());
        }
        let event_key = format!(
            "claims_released/{}",
            node_keys
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        );
        self.build.worker.bind(py).get().change(
            py,
            &event_key,
            RunChange::ClaimsReleased { node_keys },
        )
    }
}

/// Counts each statement a worker build sends without its tag, when called.
#[pyclass(frozen, module = "sqlbuild._native")]
#[derive(Debug)]
pub struct UntaggedStatements {
    build: Arc<WorkerBuild>,
}

impl UntaggedStatements {
    pub fn new(build: Arc<WorkerBuild>) -> Self {
        Self { build }
    }
}

#[pymethods]
impl UntaggedStatements {
    fn __call__(&self, py: Python<'_>) -> PyResult<()> {
        self.build.untagged_statement_sent(py)
    }
}

/// Sends a build's `ctx.log` lines through its orchestration worker, from the log sender's thread.
#[derive(Debug)]
struct WorkerLogReport {
    worker: Py<NativeOrchestrationWorker>,
}

impl NodeLogReport for WorkerLogReport {
    fn report(&self, key: &str, change: &RunChange) -> Result<(), String> {
        self.worker
            .get()
            .send_change(key, change.clone())
            .map_err(|error| error.to_string())
    }
}

/// Closing this owner stops and joins heartbeat IO but does not claim warehouse work has stopped.
#[pyclass(frozen, module = "sqlbuild._native")]
#[derive(Debug)]
pub struct NativeOrchestrationWorker {
    pub(crate) owner: Mutex<Option<WorkerOwner>>,
}

impl NativeOrchestrationWorker {
    /// Run `work` on the open owner without holding the GIL; a closed worker is unavailable.
    pub(crate) fn with_owner<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&WorkerOwner) -> PyResult<T> + Send,
    ) -> PyResult<T> {
        py.detach(|| {
            let owner = self.owner.lock().map_err(|_| unavailable())?;
            work(owner.as_ref().ok_or_else(unavailable)?)
        })
    }

    /// The most cancel grace, in seconds, a Python step gets once the worker lost its server; `None` while the server hears from it.
    pub fn lost_control_grace(&self, py: Python<'_>) -> PyResult<Option<f64>> {
        self.with_owner(py, |owner| {
            Ok(owner
                .session
                .lost_control_grace()
                .map(|grace| grace.as_secs_f64()))
        })
    }

    /// Why the worker stopped on its own after losing its control server, if it did; that is a failure, not a cancellation.
    pub fn lost_control(&self, py: Python<'_>) -> PyResult<Option<String>> {
        self.with_owner(py, |owner| Ok(owner.session.lost_control()))
    }

    /// SIGTERM may arrive before the periodic heartbeat observes the durable cancellation fact. While the server is unreachable the last observed state stands; the heartbeat sees a cancellation once it answers.
    pub fn refresh_cancellation(&self, py: Python<'_>) -> PyResult<bool> {
        self.with_owner(py, |owner| {
            if owner.session.cancel_requested() {
                return Ok(true);
            }
            match owner.runtime.block_on(owner.client.heartbeat()) {
                Ok(heartbeat) => owner.session.observe(heartbeat),
                Err(error) if error.retryable() => {}
                Err(error) => return Err(PyRuntimeError::new_err(error.to_string())),
            }
            Ok(owner.session.cancel_requested())
        })
    }

    /// Native execution reads the retained request, never caller-provided selection or settings.
    pub fn execution(
        &self,
        py: Python<'_>,
    ) -> PyResult<sqlbuild_orchestration::runs::models::RunExecution> {
        self.with_owner(py, |owner| Ok(owner.session.execution.clone()))
    }

    /// Queue `change` behind this run's earlier changes; the outbox keeps its event identity across retries. A node's start waits until the server has it, unless the server is unreachable, so a node never writes before the run records it; a terminal change waits until the server has every change.
    pub fn change(&self, py: Python<'_>, key: &str, change: RunChange) -> PyResult<()> {
        py.detach(|| self.send_change(key, change))
    }

    /// End the run as failed, naming the refusal that stopped its reports, when the server refused them but still answers; on an outage or a lost claim it can't hear this, and the worker's stderr says why instead. Why that report failed too, if it did.
    fn report_refusal(&self, exit_code: i64) -> Option<WorkerError> {
        let owner = self.owner.lock().unwrap_or_else(PoisonError::into_inner);
        let owner = owner.as_ref()?;
        let refusal = owner.outbox.refusal()?;
        let change = RunChange::Finished {
            outcome: RunOutcome::Failed,
            reason: format!(
                "{refusal}; the run's record stops there, and the worker's output on its host has the rest"
            ),
            reason_code: Some(RunReasonCode::ReportsRefused),
            exit_code: Some(exit_code),
            help: None,
        };
        let event_id = Uuid::new_v5(&owner.session.execution.claim.claim_id, b"worker-refused");
        owner
            .runtime
            .block_on(owner.client.report(event_id, change))
            .err()
    }

    /// `change` from a thread that holds no Python lock, such as the worker's log sender.
    pub fn send_change(&self, key: &str, change: RunChange) -> PyResult<()> {
        let (outbox, request) = {
            let owner = self.owner.lock().map_err(|_| unavailable())?;
            let owner: &WorkerOwner = owner.as_ref().ok_or_else(unavailable)?;
            let claim = &owner.session.execution.claim;
            (
                Arc::clone(&owner.outbox),
                RunChangeRequest {
                    event_id: Uuid::new_v5(&claim.claim_id, key.as_bytes()),
                    run_id: claim.request.run_id,
                    claim_id: Some(claim.claim_id),
                    change,
                },
            )
        };
        match request.change {
            RunChange::NodeStarted { .. } | RunChange::UntaggedStatements { .. } => {
                outbox.confirm(request)
            }
            RunChange::Finished { .. } => outbox.push(request).and_then(|()| outbox.drain()),
            _ => outbox.push(request),
        }
        .map_err(|error| match error {
            WorkerError::ConflictingChange { .. } => PyRuntimeError::new_err(error.to_string()),
            error => ControlServerLost::new_err(error.to_string()),
        })
    }

    /// Verify this retained baseline before the caller applies run settings or opens a warehouse.
    pub fn start(
        snapshot: &NativeOrchestrationSnapshot,
        py: Python<'_>,
        (server_url, bearer): (&str, &str),
        (run_id, claim_id): (String, String),
    ) -> PyResult<NativeOrchestrationWorker> {
        let identity = (
            Uuid::parse_str(&run_id).map_err(|error| PyValueError::new_err(error.to_string()))?,
            Uuid::parse_str(&claim_id).map_err(|error| PyValueError::new_err(error.to_string()))?,
        );
        let started: Instant = start_phase(py, MATCHED_PHASE)?;
        let worker: NativeOrchestrationWorker = py.detach(|| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
            let connected = runtime
                .block_on(async {
                    let client = connect_worker(server_url, bearer, identity)?;
                    let session = start_worker(&client, &snapshot.input).await?;
                    Ok::<_, WorkerError>((client, session))
                })
                .and_then(|(client, session)| {
                    let grace = session.grace;
                    let outbox = Arc::new(open_outbox(&client, (grace, session.control_lost()))?);
                    Ok((client, session, (outbox, grace)))
                });
            match connected {
                Ok((client, session, (outbox, grace))) => Ok(NativeOrchestrationWorker {
                    owner: Mutex::new(Some(WorkerOwner {
                        runtime,
                        client,
                        session,
                        outbox,
                        grace,
                    })),
                }),
                Err(error) => {
                    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
                    Err(PyRuntimeError::new_err(error.to_string()))
                }
            }
        })?;
        publish_invocation_phase(py, &phase_since(MATCHED_PHASE, started))?;
        Ok(worker)
    }
}

#[pymethods]
impl NativeOrchestrationWorker {
    /// The frozen request supplies selection and settings only after baseline verification.
    pub(crate) fn execution_json(&self, py: Python<'_>) -> PyResult<String> {
        self.with_owner(py, |owner| {
            serde_json::to_string(&owner.session.execution)
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))
        })
    }

    /// Cancellation remains sticky; a closed worker cannot authorize further work.
    pub fn cancel_requested(&self, py: Python<'_>) -> bool {
        py.detach(|| {
            self.owner.lock().map_or(true, |owner| {
                owner
                    .as_ref()
                    .is_none_or(|owner| owner.session.cancel_requested())
            })
        })
    }

    /// Retry an uncertain report with the identical event ID and change, never a new identity.
    pub(crate) fn report(
        &self,
        py: Python<'_>,
        event_id: &str,
        change_json: &str,
    ) -> PyResult<bool> {
        let event_id =
            Uuid::parse_str(event_id).map_err(|error| PyValueError::new_err(error.to_string()))?;
        let change: RunChange = serde_json::from_str(change_json)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        self.with_owner(py, |owner| {
            owner
                .runtime
                .block_on(owner.client.report(event_id, change))
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))
        })
    }

    pub(crate) fn __enter__(slf: PyRef<'_, Self>) -> PyResult<PyRef<'_, Self>> {
        if slf.owner.lock().map_err(|_| unavailable())?.is_none() {
            return Err(unavailable());
        }
        Ok(slf)
    }

    pub(crate) fn __exit__(
        &self,
        py: Python<'_>,
        _kind: &pyo3::Bound<'_, pyo3::PyAny>,
        _value: &pyo3::Bound<'_, pyo3::PyAny>,
        _traceback: &pyo3::Bound<'_, pyo3::PyAny>,
    ) -> PyResult<()> {
        self.close(py)
    }

    /// Join the heartbeat without publishing a terminal outcome or releasing physical claims.
    pub(crate) fn close(&self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| {
            let mut owner = self.owner.lock().map_err(|_| unavailable())?;
            if let Some(active) = owner.take() {
                active.close();
            }
            Ok(())
        })
    }
}

impl Drop for NativeOrchestrationWorker {
    /// GC can hold the GIL; heartbeat teardown joins native IO and never needs Python.
    fn drop(&mut self) {
        if let Ok(owner) = self.owner.get_mut()
            && let Some(owner) = owner.take()
        {
            owner.close();
        }
    }
}

/// How a consumer's code runs inside other snapshot nodes, besides its own node.
#[derive(Clone, Copy)]
pub(crate) enum RunsIn {
    Itself,
    ModelHooks,
    ModelMaterialization,
    SourceLoader,
}

/// One member of a job group built locally: how its upstream members' nodes ended, and the nodes its job selects, which those outcomes never decide.
#[derive(Clone, Debug, Default)]
pub struct LocalMemberBuild {
    pub upstream: Vec<sqlbuild_orchestration::group_outcomes::models::UpstreamOutcome>,
    pub selection: std::collections::BTreeSet<String>,
}
