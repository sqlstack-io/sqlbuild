use crate::test_types::TestControl;

pub(crate) struct LeaseCapture {
    pub(crate) lease:
        Option<tokio::sync::oneshot::Sender<dagnet_control::scheduler::models::SchedulerLease>>,
    pub(crate) shutdown: tokio::sync::watch::Sender<bool>,
}

pub(crate) struct WorkerHeartbeatTestCase {
    pub(crate) description: &'static str,
    pub(crate) interruption: fn(WorkerControl, &mut TestControl),
    pub(crate) expected_cancelled: bool,
}

pub(crate) struct WorkerRecoveryTestCase {
    pub(crate) description: &'static str,
    pub(crate) image_id: Option<&'static str>,
    pub(crate) failure_event: &'static str,
    pub(crate) expected_pending_observations: i64,
    pub(crate) expected_status: &'static str,
}

pub(crate) struct WorkerControl {
    pub(crate) store: dagnet_store::store::models::ControlStore,
    pub(crate) context: dagnet_auth::credentials::models::AuditContext,
    pub(crate) lease: dagnet_control::scheduler::models::SchedulerLease,
    pub(crate) token_id: uuid::Uuid,
    pub(crate) identity: (uuid::Uuid, uuid::Uuid),
}

/// A container API's state: the answers it gives the location container's inspect and the worker's create, then 200 and 201, the last create body, the starts, and whether the worker container runs.
pub(crate) struct FakeDocker {
    pub(crate) inspect: std::collections::VecDeque<u16>,
    pub(crate) create: std::collections::VecDeque<u16>,
    pub(crate) start: std::collections::VecDeque<u16>,
    /// Starts answer once they hold one of its permits.
    pub(crate) start_gate: std::sync::Arc<tokio::sync::Semaphore>,
    /// Inspects of the worker container so far.
    pub(crate) inspects: usize,
    /// Each inspect of the worker container takes one of its permits before it answers.
    pub(crate) inspect_gate: std::sync::Arc<tokio::sync::Semaphore>,
    pub(crate) created: Option<serde_json::Value>,
    pub(crate) starts: usize,
    pub(crate) running: bool,
    /// Inspects of the worker container answer 503 while set, as an API that can't observe it.
    pub(crate) inspect_down: bool,
    /// The name the worker's latest create asked for.
    pub(crate) name: Option<String>,
}

pub(crate) struct LaunchRetryTestCase {
    pub(crate) description: &'static str,
    /// What the container API answers the location container's inspect in turn, then 200.
    pub(crate) inspect: &'static [u16],
    /// What it answers the worker's create in turn, then 201; every create makes the container.
    pub(crate) create: &'static [u16],
    /// What it answers the worker's start in turn, then 204; every start runs the container, as a start whose answer was lost does.
    pub(crate) start: &'static [u16],
    /// Starts answered without waiting; later ones answer once the test lets them.
    pub(crate) prompt_starts: usize,
    /// Inspects of the worker container answered without waiting; later ones answer once the test lets them.
    pub(crate) prompt_inspects: usize,
    /// The launcher's extra TOML, such as its `launch_retry` table.
    pub(crate) retry: &'static str,
    /// What the test sets up before the scheduler starts, given the control database, the container API's state and the run: such as a trigger that fences recording a launch, or a container an earlier attempt left.
    pub(crate) arrange: fn(&rusqlite::Connection, &mut FakeDocker, uuid::Uuid),
    /// What the test does while the scheduler launches the run, such as playing the worker or cancelling.
    pub(crate) drive: fn(&LaunchHarness),
    /// The run's status, reason code, recorded launch retries and interrupted launches, its container's starts, and whether the container was left running.
    pub(crate) expected_outcome: (&'static str, Option<&'static str>, i64, usize, bool),
}

pub(crate) struct InterruptedLaunchTestCase {
    pub(crate) description: &'static str,
    pub(crate) launch: LaunchRetryTestCase,
    /// Lines the scheduler's log holds, with the run's ID written as `<run>`.
    pub(crate) expected_log: &'static [&'static str],
}

/// A queued run the scheduler launches through a fake container API, and how the test reaches the control server, its database and the API's state.
pub(crate) struct LaunchHarness {
    pub(crate) runtime: tokio::runtime::Runtime,
    pub(crate) control: TestControl,
    /// The scheduler's log, which a failed drive shows.
    pub(crate) scheduler_log: std::path::PathBuf,
    pub(crate) url: String,
    pub(crate) connection: rusqlite::Connection,
    pub(crate) docker: std::sync::Arc<std::sync::Mutex<FakeDocker>>,
    pub(crate) run_id: uuid::Uuid,
    pub(crate) baseline: sqlbuild_orchestration::snapshots::models::SnapshotInput,
}
