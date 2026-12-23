use crate::control_store::tests::store_test_types::Backend;
use crate::run_core::runs::models::{NodeOutcome, RunReasonCode};
use crate::sensors::models::RunEventKind;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::sensors::models::SensorFunctionOutcome;

pub(crate) struct SensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_runs: usize,
}

pub(crate) struct CustomSensorResultCase {
    pub(crate) outcome: SensorFunctionOutcome,
    pub(crate) expected_phase: &'static str,
    pub(crate) expected_cursor: Option<&'static str>,
}

pub(crate) struct SensorExecutionTestCase {
    pub(crate) description: &'static str,
    pub(crate) outcome: RunOutcome,
    pub(crate) nodes: [NodeOutcome; 2],
    pub(crate) started: [bool; 2],
    pub(crate) expected_selector: &'static str,
    pub(crate) expected_filters: &'static [&'static str],
}

pub(crate) struct GroupMemberSensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The node and run outcome the first member ends with.
    pub(crate) staging: (NodeOutcome, RunOutcome),
    /// The node and run outcome the dependent member ends with.
    pub(crate) marts: (NodeOutcome, RunOutcome),
    /// Sensors that fire once the first member ends, while the group still runs.
    pub(crate) expected_firing: &'static [&'static str],
    /// Member sensors that have fired once the dependent member ends too.
    pub(crate) expected_after_marts: &'static [&'static str],
}

pub(crate) struct SkippedMemberSensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The marts member's status and reason code.
    pub(crate) expected_marts_status: (RunStatus, Option<RunReasonCode>),
    /// Sensors that fire, with how many runs each requested.
    pub(crate) expected_fired: &'static [(&'static str, usize)],
}

pub(crate) struct BlockedMemberStatusTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The outcome of the audit the marts worker ran on the node it built; None when the worker was lost before it finished.
    pub(crate) audit: Option<NodeOutcome>,
    /// The exit code of the marts worker's own command; None when its supervisor ended the run.
    pub(crate) exit_code: Option<i64>,
    /// The marts member's status and reason code: a blocked member reads as held back upstream, and an older worker's failure keeps no code.
    pub(crate) expected_marts_status: (RunStatus, Option<RunReasonCode>),
    /// The members whose runs raised a run failure alert, sorted.
    pub(crate) expected_alerts: &'static [&'static str],
    /// The marts member's run_blocked event as (root job, root node, failed, skipped and upstream-skipped node counts); None when it raises none.
    pub(crate) expected_blocked_event: Option<ExpectedBlockedEvent>,
}

pub(crate) type ExpectedBlockedEvent = (&'static str, &'static str, [i64; 3]);

pub(crate) struct CheckEventTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The `check_event` kinds the sensor watches.
    pub(crate) kinds: &'static [&'static str],
    /// The command of an ad-hoc watched run; empty watches a job's run.
    pub(crate) adhoc_command: &'static [crate::runs::models::RunCommand],
    /// The checks whose outcome starts a run, each once.
    pub(crate) expected_checks: &'static [&'static str],
}

/// How many ticks in a row end the same way, and how they end.
pub(crate) type FailingTicks = (
    usize,
    fn() -> dagnet_server::sensors::models::SensorEvaluationOutcome,
);

pub(crate) struct SensorFailingTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How the ticks after one good tick end, oldest first: how many in a row end each way.
    pub(crate) ticks: &'static [FailingTicks],
    pub(crate) expected_failed_ticks: Option<usize>,
    pub(crate) expected_reason: Option<&'static str>,
    /// Why the newest tick was abandoned, as people see it.
    pub(crate) expected_abandoned_because: Option<dagnet_server::sensors::models::AbandonReason>,
}

pub(crate) struct FunctionCursorTestCase {
    pub(crate) description: &'static str,
    /// Whether the tick is called with an event, as source and run sensors are.
    pub(crate) with_event: bool,
    pub(crate) expected_cursor: Option<&'static str>,
}

pub(crate) struct RunKeyTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The `(job, run_key)` requests each tick returns.
    pub(crate) requests: &'static [(&'static str, &'static str)],
    pub(crate) expected_runs: usize,
}

pub(crate) struct SensorUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The runs of the job after one fails: it and its retry.
    pub(crate) expected_job_runs: usize,
}

pub(crate) struct SkipEventTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The event the next tick is called with after the stuck one is skipped.
    pub(crate) expected_next_event: &'static str,
}

pub(crate) struct SensorPermissionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The member's permissions, and the nodes of the target they cover.
    pub(crate) permissions: &'static [&'static str],
    pub(crate) nodes: &'static [&'static str],
    /// Pause, reset-cursor, skip-event and enable with a skip: applied, or why each was refused.
    pub(crate) expected_outcomes: [Result<bool, &'static str>; 4],
    /// Whether the sensor read, once an administrator pauses it, says the member may choose to skip; `None` when they can't read the sensor.
    pub(crate) expected_can_skip: Option<bool>,
}

pub(crate) struct SkipInFlightTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Operator changes before the skip, such as a pause, and after it.
    pub(crate) before_skip: &'static [dagnet_server::scheduler::models::TriggerChange],
    pub(crate) after_skip: &'static [dagnet_server::scheduler::models::TriggerChange],
    pub(crate) expected_next_event: &'static str,
}

/// A started tick, then one that ends as `tick`, with some phases stored as an earlier release wrote them.
pub(crate) struct UnreadableTickTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) tick: fn() -> dagnet_server::sensors::models::SensorEvaluationOutcome,
    /// Which phases no longer decode; `$2` is the first tick and `$3` the second.
    pub(crate) unreadable: &'static str,
    /// Newest first: each tick's outcome, and whether it says it can't be read.
    pub(crate) expected_ticks: [(&'static str, bool); 2],
    /// `None` when not failing, else the reason shown on the page and in the trigger list.
    pub(crate) expected_failing: Option<Option<&'static str>>,
}

pub(crate) struct PartialOutcomeUpgradeTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static crate::control_store::tests::schema::test_types::StoreDialect,
    /// Marks the finished run and its stored Recall facts `partial`, as a store before 0012 has them.
    pub(crate) mark_partial: &'static str,
    /// Each sensor's watched kinds before the upgrade, as stored.
    pub(crate) watched: &'static [(&'static str, &'static [&'static str])],
    /// The run's status, its terminal fact's and run_failed event's outcomes after the upgrade.
    pub(crate) expected_outcomes: [&'static str; 3],
    /// Each sensor's watched kinds after the upgrade, in its snapshot document and its trigger row.
    pub(crate) expected_watched: &'static [(&'static str, &'static [RunEventKind])],
}

/// A paused sensor turned back on by an operator, with `paused_events` of the stand-in stream appended while it was paused.
pub(crate) struct OperatorResumeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The sensor's `on_resume`.
    pub(crate) on_resume: Option<&'static str>,
    /// The earlier events appended before the pause; a tick on the first is still out when it's paused.
    pub(crate) in_flight: std::ops::Range<u128>,
    pub(crate) paused_events: std::ops::Range<u128>,
    pub(crate) resume: Option<dagnet_server::scheduler::models::SensorResume>,
    /// The refusal to turn it on, up to the time it was paused, when it's refused.
    pub(crate) expected_refusal: Option<&'static str>,
    /// The events the sensor is called with after it's turned on, in order; each starts one run.
    pub(crate) expected_events: &'static [&'static str],
}

/// A sensor first published paused, then turned on by a deployment, with events from before its publish and from while it was paused.
pub(crate) struct DeployResumeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The sensor's `on_resume`.
    pub(crate) on_resume: Option<&'static str>,
    /// The sensor's status at its first publish.
    pub(crate) first_status: &'static str,
    /// Its `when` at the first publish when it differs from the deploy's; null polls.
    pub(crate) first_when: Option<serde_json::Value>,
    /// The events the sensor is called with, in order; each starts one run.
    pub(crate) expected_events: &'static [&'static str],
}

/// Several paused sensors turned on in one batch, one of them with missed events and neither a `resume` nor an `on_resume`.
pub(crate) struct BatchResumeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The change for the sensor in the middle of the batch, which has no `on_resume`.
    pub(crate) middle: dagnet_server::scheduler::models::TriggerChange,
    /// The sensor the refusal names as needing a choice.
    pub(crate) expected_needed: &'static str,
}

/// Sensors on the four-job group's success, one without `scopes` and one on filtered runs only, on one store.
pub(crate) struct GroupScopeSensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// How often each sensor (the default one, the one asking for filtered runs, the one asking for full runs only) has fired after each step: the failures rerun, a hand-picked filter, a rerun-API rerun of the failed full run, and a full run that succeeds.
    pub(crate) expected_fired: [(usize, usize, usize); 4],
}

/// A sensor on a job's success, on one store.
pub(crate) struct JobScopeSensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// How often the sensor has fired after a run narrowed at launch, then after a full run.
    pub(crate) expected_fired: [usize; 2],
}
