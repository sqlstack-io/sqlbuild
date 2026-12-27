use std::sync::{Arc, Mutex};

use crate::platform::models::LocationHealth;
use crate::platform::types::{PlatformEvent, PlatformEventEnvelope};
use chrono::{DateTime, Utc};
use dagnet_server::health::models::StorageKind;
use serde::Deserialize;

use crate::control_store::tests::store_test_types::Backend;

pub(crate) struct WatchdogTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) leaders: usize,
    pub(crate) expected_no_leader: bool,
    pub(crate) expected_overdue: usize,
    pub(crate) expected_low_horizons: usize,
}

pub(crate) struct RetentionStepNamesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The operations whose writer turns a retention pass adds.
    pub(crate) expected_operations: &'static [&'static str],
}

pub(crate) struct LocationWatchdogTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_broken: usize,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Observation {
    pub(crate) storage_id: i64,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) payload: PlatformPayload,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PlatformPayload {
    pub(crate) platform: PlatformEvent,
}

pub(crate) struct PlatformSinkTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) initial_status: u16,
    pub(crate) expected_events: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct WebhookReceiver {
    pub(crate) state: Arc<Mutex<WebhookState>>,
    pub(crate) delivered: tokio::sync::watch::Sender<usize>,
}

#[derive(Debug)]
pub(crate) struct WebhookState {
    pub(crate) status: u16,
    pub(crate) requests: Vec<PlatformEventEnvelope>,
}

pub(crate) struct ProblemsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) leaders: usize,
    pub(crate) expected_leader: bool,
}

pub(crate) struct InstallationTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_storage: StorageKind,
}

pub(crate) struct CompileFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) finding_count: u64,
    pub(crate) listed: usize,
    pub(crate) message_chars: usize,
    /// The load error's length.
    pub(crate) error_chars: usize,
    /// The reported image's length.
    pub(crate) image_chars: usize,
    pub(crate) expected_accepted: bool,
}

pub(crate) struct FailedDeployTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// The failed deploy before and after a later generation publishes.
    pub(crate) expected_failed: serde_json::Value,
}

pub(crate) struct ProviderSecretsHealthTestCase {
    pub(crate) description: &'static str,
    /// Providers the target's `allow_missing_secrets` lists.
    pub(crate) allowed: &'static [&'static str],
    pub(crate) expected_providers: &'static [(&'static str, bool)],
    pub(crate) expected_missing: u64,
    pub(crate) expected_state: crate::platform::models::LocationState,
}

/// A location instance in a health history, by when its process started.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Instance {
    /// Started three hours before the read.
    Previous,
    /// Started 25 seconds before the read.
    Restarted,
    /// Started eight days before the read, before the history kept.
    LongRunning,
    /// An instance whose session ID carries no start time.
    Unordered,
}

/// One report in a health history: the instance, how many seconds before the read, and what it said.
pub(crate) struct Reported {
    pub(crate) instance: Instance,
    pub(crate) seconds_ago: i64,
    pub(crate) health: ReportedHealth,
}

/// What an instance said: a report of the generation, built by a health helper such as `published`.
#[derive(Clone, Copy)]
pub(crate) struct ReportedHealth(pub(crate) fn(i64) -> LocationHealth, pub(crate) i64);

pub(crate) struct LocationStateTestCase {
    pub(crate) description: &'static str,
    pub(crate) reported: Vec<Reported>,
    /// Provider checks the previous instance sent after the restart, filling the history.
    pub(crate) later_reports: usize,
    pub(crate) expected_state: crate::platform::models::LocationState,
}

/// The watchdog recording failing locations on one backend: its widest writer turn at a few failing locations and at many.
pub(crate) struct FailingLocationPagesTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) failing: [usize; 2],
    /// The failing-location events recorded after each scan: one per failing location.
    pub(crate) expected_events: [usize; 2],
}

pub(crate) struct FailingLocationTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) expected_error: &'static str,
}

pub(crate) struct SyncStateTestCase {
    pub(crate) description: &'static str,
    /// Newest first, as `recent_health` returns them.
    pub(crate) observations: Vec<
        dagnet_server::location_health::models::Observation<
            crate::platform::models::LocationHealthReport,
        >,
    >,
    pub(crate) now_minutes: i64,
    /// When the running sync started and whether it stalled; absent when none runs.
    pub(crate) expected_running: Option<(DateTime<Utc>, bool)>,
    pub(crate) expected_failing: bool,
    pub(crate) expected_stalled_problem: bool,
}

pub(crate) struct LocationVerdictTestCase {
    pub(crate) description: &'static str,
    pub(crate) state: crate::platform::models::LocationState,
    pub(crate) published: bool,
    pub(crate) sync: crate::platform::models::WarehouseSyncState,
    /// When the last connection check was, in minutes from publication; absent when none was.
    pub(crate) tested_minutes: Option<i64>,
    /// The target's other open problems, such as an overdue schedule.
    pub(crate) problems: Vec<crate::platform::models::LocationFact>,
    pub(crate) expected_fact: crate::platform::models::LocationFact,
    pub(crate) expected_tier: Option<dagnet_server::acknowledgements::models::ProblemTier>,
}

pub(crate) struct SyncHealthTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_silent_refusal: &'static str,
    pub(crate) expected_stall_tier: dagnet_server::acknowledgements::models::ProblemTier,
    pub(crate) expected_connection_tier: dagnet_server::acknowledgements::models::ProblemTier,
}

pub(crate) struct SyncCompletionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each check of the scenario, by what it checks, and whether it holds.
    pub(crate) expected_outcomes: &'static [(&'static str, bool)],
}

pub(crate) struct ProblemVerdictTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The location whose only open problem is an overdue schedule.
    pub(crate) expected_overdue: crate::platform::models::LocationVerdict,
    pub(crate) expected_tick_tier: dagnet_server::acknowledgements::models::ProblemTier,
    /// The location with nothing open.
    pub(crate) expected_calm: crate::platform::models::LocationVerdict,
}

pub(crate) struct AgedHealthTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The location running a version older than the health history, its connection check pruned.
    pub(crate) expected_aged: crate::platform::models::LocationVerdict,
    /// The location published within the health history and never checked.
    pub(crate) expected_untested: crate::platform::models::LocationVerdict,
}

pub(crate) struct FailingSyncTestCase {
    pub(crate) description: &'static str,
    /// Newest first, as `recent_health` returns them.
    pub(crate) observations: Vec<
        dagnet_server::location_health::models::Observation<
            crate::platform::models::LocationHealthReport,
        >,
    >,
    pub(crate) expected_sync: Option<crate::platform::models::FailingSync>,
}

pub(crate) struct FailingSinkTestCase {
    pub(crate) description: &'static str,
    /// Newest first, as the scan reads them.
    pub(crate) reports: Vec<crate::platform::models::SinkReport>,
    pub(crate) expected_sinks: Vec<crate::platform::models::FailingSink>,
}

/// A target's Recall delivery reports, oldest first, each as missing runs, minutes since the oldest ended, minutes since the report was made, and the error.
pub(crate) struct RecallBacklogTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) reports: Vec<(u64, i64, i64, Option<&'static str>)>,
    /// Successful reports another target makes afterwards, more than a problem scan once read.
    pub(crate) later_reports_elsewhere: usize,
    /// The backlog listed, as missing runs, minutes since passes started failing, and error; `None` when the target has no problem.
    pub(crate) expected_backlog: Option<(Option<u64>, Option<i64>, Option<&'static str>)>,
}

pub(crate) struct RecallPruneTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Each delivery report as runs missing, minutes since the oldest ended, and whether the pass failed; the watchdog scans after each, twice, as two replicas.
    pub(crate) reports: Vec<(u64, i64, bool)>,
    /// Minutes before the first report that each earlier outage recorded its warning.
    pub(crate) earlier_warnings: Vec<i64>,
    /// The fact the target's problem shows after the last report; `None` when it shows none.
    pub(crate) expected_fact: Option<crate::platform::models::LocationFact>,
    /// `prune_soon` events recorded and delivered to a platform sink.
    pub(crate) expected_events: usize,
}

pub(crate) struct StoredSinkTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// Each failing sink with its reason.
    pub(crate) expected_sinks: Vec<(String, String)>,
}

pub(crate) struct LocationSinkTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// Each reported interval's accepted, dropped and failed events, oldest first.
    pub(crate) intervals: Vec<(u64, u64, u64)>,
    /// Each failing sink with its reason and run.
    pub(crate) expected_sinks: Vec<(String, String, Option<uuid::Uuid>)>,
}

pub(crate) struct PlatformEventReadTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The readable kinds the person sees, sorted.
    pub(crate) expected_kinds: [dagnet_server::events::models::PlatformEventKind; 9],
    /// The stored type of the one event this server can't read.
    pub(crate) expected_unreadable_type: &'static str,
}

pub(crate) struct UnreadableEventTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Which reader goes first: 0 for webhook delivery, 1 for the platform sensor.
    pub(crate) reader_rotation: usize,
    /// Runs the sensor starts: one per readable event of a kind it watches.
    pub(crate) expected_sensor_runs: usize,
    /// Events the webhook receives: every readable one stored, and the skip.
    pub(crate) expected_deliveries: usize,
    /// What the problem says is wrong with the skipped event.
    pub(crate) expected_reason: &'static str,
}

pub(crate) struct SkippedEventDismissalTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The stored type of the skipped event the problem names.
    pub(crate) expected_type: &'static str,
}

/// A job group event as a release before the `job_group` rename stored it.
pub(crate) struct StoredRunKindTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// The event, the field the rename changed, its old name and the value an earlier release stored there.
    pub(crate) stored: (
        fn(uuid::Uuid) -> PlatformEvent,
        &'static str,
        &'static str,
        serde_json::Value,
    ),
    /// The field and value the delivered event carries.
    pub(crate) expected_field: (&'static str, serde_json::Value),
}

pub(crate) struct WorkWakeTestCase {
    pub(crate) description: &'static str,
    /// The change feed's bytes, as the chunks they arrive in.
    pub(crate) chunks: &'static [&'static [u8]],
    /// Whether the location wakes after each chunk.
    pub(crate) expected_wakes: &'static [bool],
}
