//! Run event lines: one when a run starts, one when it ends, oldest first, never repeated; a read that fails warns once and stops nothing.

use sqlbuild_orchestration::runs::models::RunStatus;
use sqlbuild_orchestration::store::errors::ControlError;

use crate::dev_session::_helpers::runs::{feed_runs, run_messages};
use crate::dev_session::_helpers::triggers::feed_triggers;
use crate::dev_session::models::RunFeed;
use crate::dev_session::tests::helpers::{listing, message_text, run, seen, unreadable};
use crate::dev_session::tests::test_types::{
    RunFeedTestCase, RunPollTestCase, TriggerFeedTestCase,
};

#[test]
fn given_runs_since_the_last_poll_when_read_then_each_start_and_end_is_reported_once() {
    let test_cases = [
        RunPollTestCase {
            description: "the first read only records the runs that already exist",
            seen: None,
            runs: vec![
                run(
                    2,
                    ("running", "schedule"),
                    (Some("orders_daily"), None),
                    (5, 3),
                ),
                run(1, ("success", "manual"), (Some("customers"), None), (40, 2)),
            ],
            expected_messages: Vec::new(),
        },
        RunPollTestCase {
            description: "new runs start oldest first; a run that started and ended between polls reports both",
            seen: seen(&[]),
            runs: vec![
                run(
                    3,
                    ("running", "schedule"),
                    (Some("orders_daily"), None),
                    (5, 3),
                ),
                run(
                    2,
                    ("failed", "sensor"),
                    (None, Some("new_orders_file")),
                    (12, 4),
                ),
            ],
            expected_messages: vec![
                "new_orders_file | started by sensor | running".to_owned(),
                "new_orders_file | failed \u{b7} 4 nodes | failed 12s".to_owned(),
                "orders_daily | started by schedule | running".to_owned(),
            ],
        },
        RunPollTestCase {
            description: "a seen run reports only its end, named by its kind when it has no job or trigger",
            seen: seen(&[(3, RunStatus::Running), (4, RunStatus::Running)]),
            runs: vec![
                run(4, ("warn", "manual"), (None, None), (90, 5)),
                run(
                    3,
                    ("running", "schedule"),
                    (Some("orders_daily"), None),
                    (5, 3),
                ),
            ],
            expected_messages: vec![
                "adhoc | succeeded with warnings \u{b7} 5 nodes | ok 90s".to_owned(),
            ],
        },
        RunPollTestCase {
            description: "a run already seen ending is not reported again",
            seen: seen(&[(4, RunStatus::Warn)]),
            runs: vec![run(4, ("warn", "manual"), (None, None), (90, 5))],
            expected_messages: Vec::new(),
        },
    ];

    for test_case in test_cases {
        let (messages, _) = run_messages(test_case.seen, &test_case.runs);

        assert_eq!(
            messages.iter().map(message_text).collect::<Vec<_>>(),
            test_case.expected_messages,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_listing_that_fails_or_has_an_unreadable_row_when_the_feed_polls_then_it_warns_once_and_keeps_reporting()
 {
    let customers_running = || run(1, ("running", "manual"), (Some("customers"), None), (40, 2));
    let customers_done = || run(1, ("success", "manual"), (Some("customers"), None), (40, 2));
    let test_cases = [
        RunFeedTestCase {
            description: "two failed reads between good ones warn once, and the next good read still reports the run that ended meanwhile",
            polls: vec![
                Ok(listing(vec![customers_running()], Vec::new())),
                Err(ControlError::Invalid("missing field `kind`".to_owned())),
                Err(ControlError::Invalid("database is locked".to_owned())),
                Ok(listing(vec![customers_done()], Vec::new())),
            ],
            expected_lines: vec![
                Vec::new(),
                vec![
                    "Child(Warning { title: \"runs unreadable\", detail: \"invalid control-plane data: missing field `kind`; run lines resume once the runs can be read\" })"
                        .to_owned(),
                ],
                Vec::new(),
                vec!["customers | succeeded \u{b7} 2 nodes | ok 40s".to_owned()],
            ],
        },
        RunFeedTestCase {
            description: "a run whose row can't be read is named once, from the first listing on, and the readable run beside it still reports its end",
            polls: vec![
                Ok(listing(vec![customers_running()], vec![unreadable(7, "missing field `kind`")])),
                Ok(listing(vec![customers_done()], vec![unreadable(7, "missing field `kind`")])),
            ],
            expected_lines: vec![
                vec![
                    "Child(Warning { title: \"run unreadable\", detail: \"run 00000000-0000-0000-0000-000000000007 queued at 2026-11-15T09:39:00+00:00: missing field `kind`\" })"
                        .to_owned(),
                ],
                vec!["customers | succeeded \u{b7} 2 nodes | ok 40s".to_owned()],
            ],
        },
        RunFeedTestCase {
            description: "a run seen running, then unreadable, then repaired and ended reports only its end, never a second start",
            polls: vec![
                Ok(listing(vec![customers_running()], Vec::new())),
                Ok(listing(Vec::new(), vec![unreadable(1, "missing field `kind`")])),
                Ok(listing(vec![customers_done()], Vec::new())),
            ],
            expected_lines: vec![
                Vec::new(),
                vec![
                    "Child(Warning { title: \"run unreadable\", detail: \"run 00000000-0000-0000-0000-000000000001 queued at 2026-11-15T09:39:00+00:00: missing field `kind`\" })"
                        .to_owned(),
                ],
                vec!["customers | succeeded \u{b7} 2 nodes | ok 40s".to_owned()],
            ],
        },
    ];

    for test_case in test_cases {
        let (_, lines) = test_case.polls.into_iter().fold(
            (RunFeed::default(), Vec::new()),
            |(state, mut lines), listed| {
                let (messages, state) = feed_runs(state, listed);
                lines.push(messages.iter().map(message_text).collect::<Vec<_>>());
                (state, lines)
            },
        );

        assert_eq!(lines, test_case.expected_lines, "{}", test_case.description);
    }
}

#[test]
fn given_a_trigger_read_that_fails_after_a_publication_when_the_session_reads_them_then_it_warns_once_and_the_summary_resumes()
 {
    let test_cases = [TriggerFeedTestCase {
        description: "two failed reads between good ones warn once, and the next good read shows the summary again",
        reads: vec![
            Ok(Vec::new()),
            Err(ControlError::Invalid("missing field `kind`".to_owned())),
            Err(ControlError::Invalid("database is locked".to_owned())),
            Ok(Vec::new()),
        ],
        expected_lines: vec![
            vec!["Triggers(\"none\")".to_owned()],
            vec![
                "Child(Warning { title: \"triggers unreadable\", detail: \"invalid control-plane data: missing field `kind`; the trigger summary updates once the triggers can be read\" })"
                    .to_owned(),
            ],
            Vec::new(),
            vec!["Triggers(\"none\")".to_owned()],
        ],
    }];

    for test_case in test_cases {
        let (_, lines) = test_case.reads.into_iter().fold(
            (false, Vec::new()),
            |(failing, mut lines), listed| {
                let (messages, failing) = feed_triggers(failing, listed);
                lines.push(messages.iter().map(message_text).collect::<Vec<_>>());
                (failing, lines)
            },
        );

        assert_eq!(lines, test_case.expected_lines, "{}", test_case.description);
    }
}
