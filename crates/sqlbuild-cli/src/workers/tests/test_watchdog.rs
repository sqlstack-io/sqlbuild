//! Startup may be slow even while the worker is answering.

use chrono::{TimeDelta, Utc};
use dagnet_server::groups::models::RunStatus;
use dagnet_server::run_process::models::RunObservation;

use crate::workers::tests::helpers::worker_leading;
use crate::workers::tests::test_types::{SupervisorExitTestCase, WatchdogTestCase};
use dagnet_server::sandbox_workers::models::RunProcessChild;

#[test]
fn given_an_exit_without_a_report_when_the_supervisor_stopped_the_worker_then_it_names_the_cause() {
    let test_cases = [
        SupervisorExitTestCase {
            description: "the supervisor stopped a silent worker",
            cause: Some("no heartbeat arrived"),
            cancelled: false,
            expected_code: "supervisor_stopped",
        },
        SupervisorExitTestCase {
            description: "an explicit cancellation stays cancelled",
            cause: Some("a cancellation was requested"),
            cancelled: true,
            expected_code: "cancelled",
        },
        SupervisorExitTestCase {
            description: "an unexplained exit with the same code remains a loss",
            cause: None,
            cancelled: false,
            expected_code: "run_process_lost",
        },
    ];
    for test_case in test_cases {
        let mut worker = worker_leading(2_000_000_100);
        worker.stopping = test_case
            .cause
            .map(|cause| (std::time::Instant::now(), cause));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(async {
                #[cfg(windows)]
                let (program, flag) = ("cmd", "/C");
                #[cfg(not(windows))]
                let (program, flag) = ("sh", "-c");
                let mut child = tokio::process::Command::new(program)
                    .args([flag, "exit 143"])
                    .spawn()
                    .expect("local child");
                child.wait().await.expect("exit before shutdown");
                worker.child = Some(RunProcessChild::Local(child));
                use dagnet_server::sandbox_workers::types::SupervisedRunProcess;
                let exit = worker
                    .run_process()
                    .reap::<sqlbuild_orchestration::runs::models::RunChangeRequest>(
                        None,
                        (None, std::time::Duration::ZERO),
                    )
                    .await
                    .expect("reap on shutdown");
                worker.record_exit(exit);
            });
        let (code, reason) = worker.exit_reason(test_case.cancelled);
        assert_eq!(
            serde_json::json!(code),
            test_case.expected_code,
            "{}",
            test_case.description
        );
        assert!(
            reason.contains(test_case.cause.unwrap_or("143")),
            "{}: {reason}",
            test_case.description
        );
    }
}

#[test]
fn given_a_claim_past_startup_when_supervising_then_only_silence_or_cancellation_stops_it() {
    let test_cases = [
        WatchdogTestCase {
            description: "the launched worker answered seven seconds ago",
            status: RunStatus::Launched,
            heartbeat_age: 7,
            cancelled: false,
            expected_reason: None,
        },
        WatchdogTestCase {
            description: "the queued worker is at the startup boundary",
            status: RunStatus::Queued,
            heartbeat_age: 120,
            cancelled: false,
            expected_reason: None,
        },
        WatchdogTestCase {
            description: "the launch never answered",
            status: RunStatus::Launched,
            heartbeat_age: 129,
            cancelled: false,
            expected_reason: Some("the run did not start and no heartbeat arrived for 120 seconds"),
        },
        WatchdogTestCase {
            description: "the worker answered but the run was cancelled",
            status: RunStatus::Launched,
            heartbeat_age: 1,
            cancelled: true,
            expected_reason: Some("a cancellation was requested"),
        },
        WatchdogTestCase {
            description: "a running worker has the full silence allowance",
            status: RunStatus::Running,
            heartbeat_age: 600,
            cancelled: false,
            expected_reason: None,
        },
        WatchdogTestCase {
            description: "the running worker stopped answering",
            status: RunStatus::Unresponsive,
            heartbeat_age: 601,
            cancelled: false,
            expected_reason: Some("the run process exceeded the heartbeat silence limit"),
        },
    ];
    for test_case in test_cases {
        let now = Utc::now();
        let state = RunObservation {
            observed_at: now,
            status: test_case.status,
            claimed_at: Some(now - TimeDelta::seconds(test_case.heartbeat_age.max(129))),
            last_heartbeat_at: Some(now - TimeDelta::seconds(test_case.heartbeat_age)),
            cancel_requested_at: test_case.cancelled.then_some(now),
            launch_interrupted_at: None,
            force_cancel_requested: false,
            stopping_until: None,
        };
        assert_eq!(
            state.stop_reason(None),
            test_case.expected_reason,
            "{}",
            test_case.description
        );
    }
}
