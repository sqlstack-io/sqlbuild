//! A launch interrupted before its worker's container starts, as by a lost lease, launches the run again under its claim, until the run's last launch is interrupted too and the run fails as a launch; the server log follows each step by run.

use crate::worker::helpers::{
    UNHELD, fence_every_launch, fence_first_launch, fence_first_launch_beside_created_container,
    finish_launched_run, lapse_lease_after_claim, launched_run, leave_launch,
};
use crate::worker::test_types::{InterruptedLaunchTestCase, LaunchRetryTestCase};

#[cfg(unix)]
#[test]
fn given_a_launch_interrupted_before_its_container_starts_when_the_scheduler_polls_then_the_run_launches_again()
 {
    let test_cases = [
        InterruptedLaunchTestCase {
            description: "a lease lost while the first launch is recorded launches the run again, and its worker runs it",
            launch: LaunchRetryTestCase {
                description: "the first launch fenced",
                inspect: &[],
                create: &[],
                start: &[],
                prompt_starts: 9,
                prompt_inspects: UNHELD,
                retry: "",
                arrange: fence_first_launch,
                drive: finish_launched_run,
                expected_outcome: ("success", None, 1, 1, false),
            },
            expected_log: &[
                "Run <run> claimed",
                "Run process launch for run <run> starting",
                "Run process launch for run <run> was interrupted before its container started; launch attempt 2/3",
                "Run process launch for run <run> starting (launch 2, attempt 1)",
                "Run process launched for run <run>",
            ],
        },
        InterruptedLaunchTestCase {
            description: "a container the interrupted launch created but never started, holding the credential the relaunch revokes, is replaced, so the relaunched worker connects and runs the run",
            launch: LaunchRetryTestCase {
                description: "the first launch fenced beside a created container",
                inspect: &[],
                create: &[409],
                start: &[],
                prompt_starts: 9,
                prompt_inspects: UNHELD,
                retry: "",
                arrange: fence_first_launch_beside_created_container,
                drive: finish_launched_run,
                expected_outcome: ("success", None, 1, 1, false),
            },
            expected_log: &["launch attempt 2/3", "Run process launched for run <run>"],
        },
        InterruptedLaunchTestCase {
            description: "a lease that lapses after an interrupted launch, so the scheduler polls without it, launches the run again once the scheduler leads again",
            launch: LaunchRetryTestCase {
                description: "the lease lapsed after the claim",
                inspect: &[],
                create: &[],
                start: &[],
                prompt_starts: 9,
                prompt_inspects: UNHELD,
                retry: "",
                arrange: lapse_lease_after_claim,
                drive: finish_launched_run,
                expected_outcome: ("success", None, 1, 1, false),
            },
            expected_log: &[
                "Run <run> claimed",
                "launch attempt 2/3",
                "Run process launched for run <run>",
            ],
        },
        InterruptedLaunchTestCase {
            description: "a lease lost while each launch is recorded fails the run as a launch once its third is interrupted",
            launch: LaunchRetryTestCase {
                description: "every launch fenced",
                inspect: &[],
                create: &[],
                start: &[],
                prompt_starts: 9,
                prompt_inspects: UNHELD,
                retry: "",
                arrange: fence_every_launch,
                drive: leave_launch,
                expected_outcome: ("failed", Some("launch_failed"), 2, 0, false),
            },
            expected_log: &[
                "Run <run> claimed",
                "Run process launch for run <run> starting",
                "launch attempt 2/3",
                "launch attempt 3/3",
                "Run <run> ended failed (launch_failed): the run process's launch was interrupted 3 times before its container started",
            ],
        },
    ];
    for test_case in test_cases {
        let (outcome, log) = launched_run(&test_case.launch);
        assert_eq!(
            (
                outcome.0.as_str(),
                outcome.1.as_deref(),
                outcome.2,
                outcome.3,
                outcome.4
            ),
            test_case.launch.expected_outcome,
            "{}:\n{log}",
            test_case.description
        );
        let missing: Vec<&str> = test_case
            .expected_log
            .iter()
            .copied()
            .filter(|line| !log.contains(line))
            .collect();
        assert!(
            missing.is_empty(),
            "{}: the log lacks {missing:?}:\n{log}",
            test_case.description
        );
    }
}
