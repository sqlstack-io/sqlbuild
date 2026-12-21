use std::time::Duration;

use crate::worker::_helpers::session::lost_control_grace;
use crate::worker::constants::CONTROL_STOP_MARGIN;
use crate::worker::main::parse_max_cancel_grace::parse_max_cancel_grace;
use crate::worker::tests::test_types::{
    KillDueTestCase, LostControlGraceTestCase, MaxCancelGraceTestCase,
};
use dagnet_server::worker::constants::WORKER_SILENCE_LIMIT;
use dagnet_server::worker::main::kill_due::kill_due;

#[test]
fn given_a_stopping_worker_when_its_supervisor_checks_then_it_kills_once_the_steps_grace_is_spent_or_capped()
 {
    let test_cases = [
        KillDueTestCase {
            description: "no stopping step, before the sixty-second stop wait",
            elapsed_seconds: 59,
            stopping_left_seconds: 0,
            expected_kill: false,
        },
        KillDueTestCase {
            description: "no stopping step, at the stop wait",
            elapsed_seconds: 60,
            stopping_left_seconds: 0,
            expected_kill: true,
        },
        KillDueTestCase {
            description: "a long grace is honoured past the stop wait",
            elapsed_seconds: 179,
            stopping_left_seconds: 1,
            expected_kill: false,
        },
        KillDueTestCase {
            description: "a spent grace kills past the stop wait",
            elapsed_seconds: 180,
            stopping_left_seconds: 0,
            expected_kill: true,
        },
        KillDueTestCase {
            description: "a step with no grace left still gets the stop wait",
            elapsed_seconds: 30,
            stopping_left_seconds: 0,
            expected_kill: false,
        },
        KillDueTestCase {
            description: "more grace than the cap waits until the cap",
            elapsed_seconds: 599,
            stopping_left_seconds: 3_000,
            expected_kill: false,
        },
        KillDueTestCase {
            description: "more grace than the cap kills at the cap",
            elapsed_seconds: 600,
            stopping_left_seconds: 3_000,
            expected_kill: true,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            kill_due(
                Duration::from_secs(test_case.elapsed_seconds),
                Duration::from_secs(test_case.stopping_left_seconds),
                Duration::from_secs(600),
            ),
            test_case.expected_kill,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_max_cancel_grace_when_parsing_then_only_durations_of_at_least_a_minute_are_caps() {
    let test_cases = [
        MaxCancelGraceTestCase {
            description: "ten minutes",
            text: "10m",
            expected_cap: Ok(600),
        },
        MaxCancelGraceTestCase {
            description: "one minute, the shortest",
            text: " 1m ",
            expected_cap: Ok(60),
        },
        MaxCancelGraceTestCase {
            description: "under a minute",
            text: "30s",
            expected_cap: Err(
                "invalid control-plane data: max_cancel_grace must be a duration of at least 1m, such as \"10m\", not \"30s\"",
            ),
        },
        MaxCancelGraceTestCase {
            description: "a calendar duration",
            text: "1 month",
            expected_cap: Err(
                "invalid control-plane data: max_cancel_grace must be a duration of at least 1m, such as \"10m\", not \"1 month\"",
            ),
        },
        MaxCancelGraceTestCase {
            description: "not a duration",
            text: "soon",
            expected_cap: Err(
                "invalid control-plane data: max_cancel_grace must be a duration of at least 1m, such as \"10m\", not \"soon\"",
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            parse_max_cancel_grace(test_case.text)
                .map(|cap| cap.as_secs())
                .map_err(|error| error.to_string()),
            test_case.expected_cap.map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_worker_that_lost_its_server_when_stopping_its_steps_then_they_stop_before_the_server_releases_its_claims()
 {
    let test_cases = [
        LostControlGraceTestCase {
            description: "lost soon after its last heartbeat",
            silent_seconds: 10,
            expected_grace_seconds: 470,
            expected_before_release: true,
        },
        LostControlGraceTestCase {
            description: "lost after five silent minutes",
            silent_seconds: 300,
            expected_grace_seconds: 180,
            expected_before_release: true,
        },
        LostControlGraceTestCase {
            description: "lost at the longest control grace gets the shortest step grace",
            silent_seconds: 480,
            expected_grace_seconds: 5,
            expected_before_release: false,
        },
        LostControlGraceTestCase {
            description: "lost after the silence limit still gets the shortest step grace",
            silent_seconds: 900,
            expected_grace_seconds: 5,
            expected_before_release: false,
        },
    ];
    for test_case in test_cases {
        let silent: Duration = Duration::from_secs(test_case.silent_seconds);
        let grace: Duration = lost_control_grace(silent);
        assert_eq!(
            grace.as_secs(),
            test_case.expected_grace_seconds,
            "{}",
            test_case.description
        );
        assert_eq!(
            silent + grace + CONTROL_STOP_MARGIN <= WORKER_SILENCE_LIMIT,
            test_case.expected_before_release,
            "{}",
            test_case.description
        );
    }
}
