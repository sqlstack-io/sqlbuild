//! A container API that fails for a moment delays a run's launch instead of failing it; one that keeps failing fails it as unavailable, a cancel ends a waiting launch at once, and a container that started despite a failed answer is monitored, not launched again, a launch that gives up without stopping its container keeps watching it, and a worker that finishes while the scheduler gives up or cancels its launch never stops the scheduler, and a container that already ran is never started again. A create the API refuses fails the run with the API's answer, and a finished run's container goes once its ending is recorded, a failed one's only after the failed-container retention.

use crate::worker::helpers::{
    UNHELD, arrange_nothing, cancel_waiting_launch, finish_and_see_removed,
    finish_before_start_answers, finish_launched_run, finish_while_cancel_ends_launch,
    finish_while_inspection_fails, finish_while_launch_gives_up, give_up_while_stop_fails,
    launched_run, leave_launch, leave_ran_container, see_failed_container_kept,
    see_failed_container_removed,
};
use crate::worker::test_types::{InterruptedLaunchTestCase, LaunchRetryTestCase};

#[cfg(unix)]
#[test]
fn given_a_container_api_that_fails_when_a_run_launches_then_the_launch_waits_and_retries() {
    const QUICK: &str = "[sandbox_workers.docker.launch_retry]\nmax_attempts = 3\ninitial_delay_seconds = 0.2\nmax_delay_seconds = 0.5\njitter = false\n";
    const ONCE: &str = "[sandbox_workers.docker.launch_retry]\nmax_attempts = 1\n";
    const SLOW: &str =
        "[sandbox_workers.docker.launch_retry]\ninitial_delay_seconds = 60\njitter = false\n";
    let test_cases = [
        LaunchRetryTestCase {
            description: "one failed inspect of the location container, then the default retry launches it",
            inspect: &[500],
            create: &[],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: "",
            arrange: arrange_nothing,
            drive: finish_launched_run,
            expected_outcome: ("success", None, 1, 1, false),
        },
        LaunchRetryTestCase {
            description: "an inspect that keeps failing ends the run unavailable after the attempt limit",
            inspect: &[500, 500, 500, 500, 500, 500],
            create: &[],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: QUICK,
            arrange: arrange_nothing,
            drive: leave_launch,
            expected_outcome: ("failed", Some("sandbox_worker_unavailable"), 2, 0, false),
        },
        LaunchRetryTestCase {
            description: "a cancel while the launch waits ends the run cancelled without waiting out the delay",
            inspect: &[500],
            create: &[],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: SLOW,
            arrange: arrange_nothing,
            drive: cancel_waiting_launch,
            expected_outcome: ("cancelled", Some("cancelled"), 1, 0, false),
        },
        LaunchRetryTestCase {
            description: "a create whose answer was lost finds its container on the retry and starts it",
            inspect: &[],
            create: &[500, 409],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: QUICK,
            arrange: arrange_nothing,
            drive: finish_launched_run,
            expected_outcome: ("success", None, 1, 1, false),
        },
        LaunchRetryTestCase {
            description: "a start whose answer was lost while its container started hands the worker to monitoring, so a cancel stops the container",
            inspect: &[],
            create: &[],
            start: &[500],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: SLOW,
            arrange: arrange_nothing,
            drive: cancel_waiting_launch,
            expected_outcome: ("cancelled", Some("cancelled"), 1, 1, false),
        },
        LaunchRetryTestCase {
            description: "a worker that runs its whole run before its start answers 500 leaves the run as it reported, records no retry, and the scheduler keeps going",
            inspect: &[],
            create: &[],
            start: &[500],
            prompt_starts: 0,
            prompt_inspects: UNHELD,
            retry: SLOW,
            arrange: arrange_nothing,
            drive: finish_before_start_answers,
            expected_outcome: ("success", None, 0, 1, false),
        },
        LaunchRetryTestCase {
            description: "a worker that runs its whole run while the scheduler stops the container of a launch out of attempts leaves the run as it reported, and the scheduler keeps going",
            inspect: &[],
            create: &[],
            start: &[500],
            prompt_starts: 9,
            prompt_inspects: 0,
            retry: ONCE,
            arrange: arrange_nothing,
            drive: finish_while_launch_gives_up,
            expected_outcome: ("success", None, 0, 1, false),
        },
        LaunchRetryTestCase {
            description: "a worker that starts and stops cancelled while the scheduler ends its cancelled waiting launch leaves the run as it reported, and the scheduler keeps going",
            inspect: &[],
            create: &[500],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: 0,
            retry: SLOW,
            arrange: arrange_nothing,
            drive: finish_while_cancel_ends_launch,
            expected_outcome: ("cancelled", Some("cancelled"), 1, 0, false),
        },
        LaunchRetryTestCase {
            description: "a worker that runs its whole run in the container a lost start answer started, while the API can't inspect that container, leaves the run as it reported and stays watched until the container stops",
            inspect: &[],
            create: &[],
            start: &[500],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: SLOW,
            arrange: arrange_nothing,
            drive: finish_while_inspection_fails,
            expected_outcome: ("success", None, 1, 1, false),
        },
        LaunchRetryTestCase {
            description: "a launch out of attempts that can't stop the container a lost start answer started ends the run unavailable and watches the container until it stops, and the scheduler keeps going",
            inspect: &[],
            create: &[],
            start: &[500],
            prompt_starts: 0,
            prompt_inspects: UNHELD,
            retry: ONCE,
            arrange: arrange_nothing,
            drive: give_up_while_stop_fails,
            expected_outcome: ("failed", Some("sandbox_worker_unavailable"), 0, 1, false),
        },
        LaunchRetryTestCase {
            description: "a create that finds the run's container already ran, as an earlier attempt's would, watches it rather than starting it again",
            inspect: &[],
            create: &[409],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: "",
            arrange: leave_ran_container,
            drive: see_failed_container_kept,
            expected_outcome: ("failed", Some("run_process_lost"), 0, 1, false),
        },
        LaunchRetryTestCase {
            description: "a failed run's container goes once the failure is recorded when nothing retains failures",
            inspect: &[],
            create: &[409],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: "failed_container_retention = \"0s\"\n",
            arrange: leave_ran_container,
            drive: see_failed_container_removed,
            expected_outcome: ("failed", Some("run_process_lost"), 0, 1, false),
        },
        LaunchRetryTestCase {
            description: "a finished run's container goes once its ending is recorded",
            inspect: &[],
            create: &[],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: "",
            arrange: arrange_nothing,
            drive: finish_and_see_removed,
            expected_outcome: ("success", None, 0, 1, false),
        },
    ];
    for test_case in test_cases {
        let (status, reason_code, retries, starts, left_running) = launched_run(&test_case).0;
        assert_eq!(
            (
                status.as_str(),
                reason_code.as_deref(),
                retries,
                starts,
                left_running
            ),
            test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[cfg(unix)]
#[test]
fn given_a_container_api_that_refuses_a_create_when_a_run_launches_then_the_run_fails_with_its_answer()
 {
    let test_cases = [InterruptedLaunchTestCase {
        description: "a create refused with a 4xx fails the run at once, naming the API's answer",
        launch: LaunchRetryTestCase {
            description: "a refused create",
            inspect: &[],
            create: &[400],
            start: &[],
            prompt_starts: 9,
            prompt_inspects: UNHELD,
            retry: "",
            arrange: arrange_nothing,
            drive: leave_launch,
            expected_outcome: ("failed", Some("launch_failed"), 0, 0, false),
        },
        expected_log: &[
            "Run <run> ended failed (launch_failed): the run process could not be launched: ",
            "400 Bad Request",
            "invalid reference format: repository name must be lowercase",
        ],
    }];
    for test_case in test_cases {
        let ((status, reason_code, retries, starts, left_running), log) =
            launched_run(&test_case.launch);
        assert_eq!(
            (
                status.as_str(),
                reason_code.as_deref(),
                retries,
                starts,
                left_running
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
