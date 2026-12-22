//! Leadership scenarios run independently on both supported engines.

use crate::control_store::tests::store_test_types::Backend;

pub(crate) struct CalendarBatchTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_reports: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct LeadershipTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_epoch: i64,
}

pub(crate) struct MigratedConcurrencySourceTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The concurrency source an older release stored in each job's definition.
    pub(crate) stored_source: &'static str,
    /// Whether a manual run of the job is refused before migration 0004.
    pub(crate) expected_refused_before: bool,
    pub(crate) expected_resolved_concurrency: serde_json::Value,
    pub(crate) expected_ticks: usize,
    /// Runs queued after the migrations, as `origin count`; sensors published before 0005 wait for a republish.
    pub(crate) expected_runs: &'static [&'static str],
    /// A job page read and a group run request after 0004, before the location publishes again.
    pub(crate) expected_until_republished: [&'static str; 2],
    /// The same once the location has published again.
    pub(crate) expected_after_republish: [&'static str; 2],
}

pub(crate) struct GroupScheduleOldDocumentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The concurrency source an older release stored with each job.
    pub(crate) stored_source: &'static str,
    /// The scheduler cycle after 0004, before the location publishes again: `ok` when it carries on.
    pub(crate) expected_cycle: &'static str,
    /// Ticks that cycle takes, from the other location's schedule.
    pub(crate) expected_ticks: usize,
    /// The triggers the live problems list as skipped meanwhile, as `name: reason`.
    pub(crate) expected_skipped: &'static [&'static str],
    /// Ticks the next cycle takes once the location has published again.
    pub(crate) expected_ticks_after_republish: usize,
}

pub(crate) struct PinnedOldDocumentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The concurrency source an older release stored in the snapshot's jobs document.
    pub(crate) stored_source: &'static str,
    /// Advancing the location's groups: `ok` when it carries on.
    pub(crate) expected_advance: &'static str,
    /// Every run afterwards, as `job status: reason`.
    pub(crate) expected_runs: &'static [&'static str],
}

pub(crate) struct FailedJobRunOldDocumentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The concurrency source an older release stored with each job.
    pub(crate) stored_source: &'static str,
    /// The outcome of each worker report: started, the node finished, the run failed.
    pub(crate) expected_reports: [&'static str; 3],
    /// Every run afterwards, as `job status: reason`.
    pub(crate) expected_runs: &'static [&'static str],
}

pub(crate) struct ClaimOldDocumentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The concurrency source an older release stored in the snapshot's documents.
    pub(crate) stored_source: &'static str,
    /// The claimed run, as `location job`.
    pub(crate) expected_claimed: &'static str,
    /// The group member whose snapshot can't be read, as `job status: reason`.
    pub(crate) expected_member: &'static str,
}

pub(crate) struct AdhocOldDocumentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The ad hoc plan check's outcome.
    pub(crate) expected_check: &'static str,
}

pub(crate) struct UnreadableSensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// What an earlier release left behind, applied after the sensor's first check.
    pub(crate) earlier_form: &'static str,
    /// The second scheduler cycle: `ok` when it carries on.
    pub(crate) expected_cycle: &'static str,
    /// The triggers the live problems list as skipped afterwards, as `name: reason`.
    pub(crate) expected_skipped: &'static [&'static str],
    /// Runs the sensor has queued by then.
    pub(crate) expected_sensor_runs: i64,
    /// `sensor_rechecked` events recorded by then; a completed re-check withdraws its problem.
    pub(crate) expected_rechecked_events: i64,
    /// Checks the healthy sensor `watch_overdue` has completed by then.
    pub(crate) expected_healthy_checks: i64,
}

pub(crate) struct RunningMemberOldDocumentTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The concurrency source an older release stored in the snapshot's jobs document.
    pub(crate) stored_source: &'static str,
    /// Every run after the pass that meets the unreadable snapshot, as `job status: reason`.
    pub(crate) expected_while_running: &'static [&'static str],
    /// The runs asked to cancel by then.
    pub(crate) expected_cancel_requested: &'static [&'static str],
    /// Every run after the running member stops and the next pass, as `job status: reason`.
    pub(crate) expected_after: &'static [&'static str],
}

pub(crate) struct UnreadableScheduleRepublishTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The schedule as first published.
    pub(crate) published: serde_json::Value,
    /// Operator changes made before the republish.
    pub(crate) operator_changes: &'static [dagnet_server::scheduler::models::TriggerChange],
    /// The stored definition an earlier release left, which no longer decodes.
    pub(crate) earlier_form: serde_json::Value,
    /// The schedule as republished.
    pub(crate) republished: serde_json::Value,
    /// The schedule's status and operator status after the republish.
    pub(crate) expected_status: (&'static str, Option<&'static str>),
    /// Whether the next due time is the same before and after the republish.
    pub(crate) expected_same_next_due: bool,
    /// The live problems after the republish, as `name: reason`, then after the next scheduler cycle.
    pub(crate) expected_problems: [Vec<String>; 2],
}

pub(crate) struct SensorRecheckTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The live problems while the re-check runs: skipped triggers as `name: reason`, then re-checked sensors.
    pub(crate) expected_while_checking: (&'static [&'static str], &'static [&'static str]),
    /// The re-checked sensors once it completes.
    pub(crate) expected_after: &'static [&'static str],
}

pub(crate) struct CoveredTickTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The skipped triggers listed before and after the covered tick, as `name: reason`.
    pub(crate) expected_skipped: &'static [&'static str],
}

/// A sensor whose check fails with an error of its own, while another sensor is healthy.
pub(crate) struct FailedSensorTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The triggers the live problems list as skipped after it fails, as `name: reason`.
    pub(crate) expected_skipped: &'static [&'static str],
    /// Checks the healthy sensor `watch_overdue` has completed by then.
    pub(crate) expected_healthy_checks: i64,
    /// The triggers listed as skipped once the failed check completes after all.
    pub(crate) expected_skipped_after: &'static [&'static str],
}

/// An operator skipping the event of a sensor whose newest tick can't be read.
pub(crate) struct UnreadableSkipTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Changes applied before the skip, such as pausing the sensor.
    pub(crate) before: &'static [dagnet_server::scheduler::models::TriggerChange],
    /// The refusal, as the operator reads it.
    pub(crate) expected_refusal: &'static str,
}

/// A sensor whose check fails three times: twice denied with a different decision, then with other text.
pub(crate) struct FailedAttemptsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Characters of padding after the first denial's reason.
    pub(crate) padding: usize,
    /// `trigger_skipped` events recorded for the attempts.
    pub(crate) expected_events: i64,
    /// How the one live problem, as `name: reason`, starts.
    pub(crate) expected_start: &'static str,
    /// How it ends.
    pub(crate) expected_end: &'static str,
    /// The characters it holds after the sensor's name and the fixed wording.
    pub(crate) expected_error_chars: usize,
}

pub(crate) struct BusyWriterLeaseTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How long another transaction holds the writer lock: past the lease's time to live.
    pub(crate) hold: std::time::Duration,
    /// Whether each renewal while the writer is held succeeds within a renewal interval, and whether the scheduler still leads once the writer lets go.
    pub(crate) expected_outcome: (Vec<bool>, bool),
}

pub(crate) struct HeldLeaseRowTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether a renewal while another session holds the lease row fails as an outage to wait out, and whether the next renewal succeeds once the row is free.
    pub(crate) expected_outcome: (bool, bool),
}

/// A lease renewal kept waiting past the warning point, and the warning it logs.
#[derive(Debug)]
pub(crate) struct SlowRenewalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Whether the renewal succeeded, how many warnings it logged, what each says it waited on and which writer held the lock, and how long each says it had waited.
    pub(crate) expected_outcome: (bool, usize, Vec<(String, String)>, Vec<u64>),
}

/// A lease renewed too late, and the fence line it logs.
#[derive(Debug)]
pub(crate) struct LateRenewalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// How many other holders take the lapsed lease before the late renewal: none, or one.
    pub(crate) takeovers: usize,
    pub(crate) expected_lines: Vec<String>,
}
