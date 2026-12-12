//! A failing sync waits at most a minute, never stops for an unreached warehouse, waits out a slow control server before it reports failing, resumes once the server answers, and plans again after a retried page.

use chrono::Utc;
use serde_json::{Value, json};

use sqlbuild_orchestration::platform::models::{LocationHealth, WarehouseSyncFailure};
use tokio::time::Instant;

use crate::native_commands::_helpers::location::execution::metadata_sync;
use crate::native_commands::_helpers::location::sync_outcomes::{failure_reason, slow_answer};
use crate::native_commands::_helpers::location::sync_report::metadata_health_of;
use crate::native_commands::tests::helpers::{
    current_control, delivered_page, gateway_refused_request, one_location, reconciling_sync,
    refused_connection, state_event, timed_out_request, unreadable_answer,
};
use crate::native_commands::tests::test_types::{
    AcknowledgedPageTestCase, FakeControl, RetriedReplanTestCase, ServerRecoveryTestCase,
    SlowAnswerTestCase, SlowServerTestCase, UnreachedReadsTestCase,
};

#[test]
fn given_reads_that_never_reach_the_warehouse_when_retrying_then_they_wait_at_most_a_minute_and_never_stop()
 {
    let test_cases = [UnreachedReadsTestCase {
        description: "eight unreached reads, then five that reached the warehouse",
        unreached: 8,
        reached: 5,
        expected_waits: (
            vec![
                Some(30),
                Some(60),
                Some(60),
                Some(60),
                Some(60),
                Some(60),
                Some(60),
                Some(60),
            ],
            vec![Some(30), Some(60), Some(60), Some(60), None],
        ),
        expected_halted: true,
    }];
    for test_case in test_cases {
        let mut state = metadata_sync((one_location(), 1), (3600, 0));
        state.begin_sync(Utc::now());
        let unreached: Vec<Option<u64>> = (0..test_case.unreached)
            .map(|_| state.fail_read((false, true)).map(|wait| wait.as_secs()))
            .collect();
        let reached: Vec<Option<u64>> = (0..test_case.reached)
            .map(|_| state.fail_read((false, false)).map(|wait| wait.as_secs()))
            .collect();
        assert_eq!(
            ((unreached, reached), state.halted),
            (test_case.expected_waits, test_case.expected_halted),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_server_that_fails_then_answers_when_delivering_then_the_sync_resumes_by_itself() {
    const BUSY: (u16, Option<&str>) = (503, Some("pool_exhausted"));
    let test_cases = [
        ServerRecoveryTestCase {
            description: "the page and its health report fail twice, then the server answers",
            answers: &[(503, None), (503, None), (503, None), (503, None)],
            attempts: 3,
            expected_attempts: vec![(30, true), (30, true), (0, false)],
            expected_outcome: (
                true,
                Some("Run history sync recovered after 0 min; 1 page caught up.\n"),
            ),
        },
        ServerRecoveryTestCase {
            description: "a busy control database is waited out with the same page and never reported failing",
            answers: &[BUSY, BUSY, BUSY],
            attempts: 4,
            expected_attempts: vec![(5, false), (10, false), (20, false), (0, false)],
            expected_outcome: (true, None),
        },
    ];
    for test_case in test_cases {
        let (mut state, attempts) =
            delivered_page((test_case.answers, true), (test_case.attempts, None));
        assert_eq!(
            (
                attempts,
                (
                    state.pending.is_none(),
                    state.take_recovery_line(Utc::now())
                ),
            ),
            (
                test_case.expected_attempts,
                (
                    test_case.expected_outcome.0,
                    test_case.expected_outcome.1.map(str::to_owned)
                ),
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_retried_page_the_server_already_committed_when_the_retry_applies_nothing_then_the_sync_plans_again()
 {
    const BUSY: (u16, Option<&str>) = (503, Some("pool_exhausted"));
    let test_cases = [
        RetriedReplanTestCase {
            description: "a page whose answer was lost after the server committed it, with its health report also failing, retried once",
            answers: &[(502, None), (502, None)],
            attempts: 2,
            expected_outcome: (true, true),
        },
        RetriedReplanTestCase {
            description: "a page cut off by a busy control database after some chunks, retried once",
            answers: &[BUSY],
            attempts: 2,
            expected_outcome: (true, true),
        },
        RetriedReplanTestCase {
            description: "a page delivered once that changed nothing does not plan again",
            answers: &[],
            attempts: 1,
            expected_outcome: (true, false),
        },
    ];
    for test_case in test_cases {
        let (mut state, _) = delivered_page((test_case.answers, false), (test_case.attempts, None));
        assert_eq!(
            (state.pending.is_none(), state.take_replan()),
            test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_control_server_too_slow_to_take_a_page_when_delivering_then_the_sync_waits_quietly_and_reports_failing_only_after_the_failing_period()
 {
    const BUSY: (u16, Option<&str>) = (503, Some("pool_exhausted"));
    const SLOW: &str = "the control server was too slow to answer for 10 min: All 10 control database connections were busy for 30 s; it has taken no page since this location started";
    let test_cases = [
        SlowServerTestCase {
            description: "six busy answers within the failing period are waited out with the same page, never failing",
            answers: &[BUSY, BUSY, BUSY, BUSY, BUSY, BUSY],
            attempts: (7, None),
            expected_attempts: vec![
                (5, false),
                (10, false),
                (20, false),
                (40, false),
                (60, false),
                (60, false),
                (0, false),
            ],
            expected_outcome: (None, None),
        },
        SlowServerTestCase {
            description: "busy answers that go on past the failing period report the sync failing, saying the server was slow",
            answers: &[BUSY, BUSY, BUSY, BUSY],
            attempts: (3, Some(2)),
            expected_attempts: vec![(5, false), (10, false), (30, true)],
            expected_outcome: (Some(3), Some(SLOW)),
        },
        SlowServerTestCase {
            description: "another failure between slow answers ends their run, so a slow answer after it starts a new failing period instead of failing at once",
            answers: &[BUSY, (502, None), (200, None), BUSY],
            attempts: (3, Some(2)),
            expected_attempts: vec![(5, false), (30, true), (5, true)],
            expected_outcome: (
                Some(3),
                Some(
                    "the control server was too slow to answer for 0 min: All 10 control database connections were busy for 30 s; it has taken no page since this location started",
                ),
            ),
        },
        SlowServerTestCase {
            description: "a page delivered after the sync failed for a slow server ends the streak, so the next slow answer waits quietly again",
            answers: &[BUSY, BUSY, BUSY, BUSY],
            attempts: (4, Some(2)),
            expected_attempts: vec![(5, false), (10, false), (30, true), (0, false)],
            expected_outcome: (None, None),
        },
    ];
    for test_case in test_cases {
        let (state, attempts) = delivered_page((test_case.answers, true), test_case.attempts);
        let reported = metadata_health_of(
            &state,
            (Instant::now(), Some(WarehouseSyncFailure::Delivery), None),
            Utc::now(),
        );
        let LocationHealth::WarehouseSync { error, .. } = reported else {
            panic!("a warehouse sync report");
        };
        assert_eq!(
            (
                attempts,
                (state.pending.as_ref().map(|page| page.deliveries), error)
            ),
            (
                test_case.expected_attempts,
                (
                    test_case.expected_outcome.0,
                    test_case.expected_outcome.1.map(str::to_owned)
                ),
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_page_the_server_did_not_acknowledge_when_the_sync_goes_on_then_it_sends_that_page_again_and_reads_on_only_after_a_200()
 {
    const TAKEN: &str = "the control server was too slow to answer for 0 min: busy; the last page it took was the janitor events page of 1 record, at now";
    let test_cases = [
        AcknowledgedPageTestCase {
            description: "the server took the first page, but a gateway lost its answer",
            page_answers: &[502],
            expected_outcome: (
                vec![0, 0, 1, 2],
                true,
                vec![None, Some("event-01".into()), Some("event-03".into())],
                TAKEN,
            ),
        },
        AcknowledgedPageTestCase {
            description: "the server failed partway through the first page",
            page_answers: &[500],
            expected_outcome: (
                vec![0, 0, 1, 2],
                true,
                vec![None, Some("event-01".into()), Some("event-03".into())],
                TAKEN,
            ),
        },
        AcknowledgedPageTestCase {
            description: "the server answered busy twice before it took the first page",
            page_answers: &[503, 503],
            expected_outcome: (
                vec![0, 0, 0, 1, 2],
                true,
                vec![None, Some("event-01".into()), Some("event-03".into())],
                TAKEN,
            ),
        },
    ];
    let pages: Vec<Value> = [0..2, 2..4, 4..5]
        .into_iter()
        .enumerate()
        .map(|(index, events)| {
            let records: Vec<Value> = events
                .clone()
                .map(|event| state_event(&format!("event-{event:02}")))
                .collect();
            json!({
                "records": records,
                "next_after": (index < 2).then(|| [format!("event-{:02}", events.end - 1)]),
            })
        })
        .collect();
    for test_case in test_cases {
        let (mut state, requests, reads) = reconciling_sync(
            (
                current_control,
                FakeControl {
                    held: Vec::new(),
                    tokens: json!([]),
                    requests: Vec::new(),
                    page_answers: test_case.page_answers.to_vec(),
                },
            ),
            (&pages, pages.len() + test_case.page_answers.len()),
        );
        let posted: Vec<&Value> = requests
            .iter()
            .filter(|(path, _)| path.ends_with("/metadata"))
            .map(|(_, body)| body)
            .collect();
        let read_page = |body: &Value| -> usize {
            pages
                .iter()
                .position(|page| page["records"][0] == body["records"][0])
                .expect("a page read")
        };
        let same_bodies: bool = posted
            .windows(2)
            .all(|pair| read_page(pair[0]) != read_page(pair[1]) || pair[0] == pair[1]);
        state.wait_out_slow_server("busy".to_owned(), Utc::now());
        let reason: String = state.slow_server_reason(Utc::now()).unwrap_or_default();
        let reported: String = reason
            .split_once(", at ")
            .filter(|(_, at)| {
                chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%d %H:%M:%S UTC")
                    .is_ok_and(|at| (Utc::now().naive_utc() - at).num_seconds().abs() < 60)
            })
            .map_or_else(|| reason.clone(), |(named, _)| format!("{named}, at now"));
        assert_eq!(
            (
                posted
                    .iter()
                    .map(|body| read_page(body))
                    .collect::<Vec<_>>(),
                same_bodies,
                reads
                    .iter()
                    .map(|read| read["janitor_events"]["after"][0]
                        .as_str()
                        .map(str::to_owned))
                    .collect::<Vec<_>>(),
                reported.as_str(),
            ),
            test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_delivery_that_fails_when_it_is_classed_then_only_a_busy_answer_or_a_timeout_is_a_slow_server_and_its_reason_says_what_it_met()
 {
    let test_cases = [
        SlowAnswerTestCase {
            description: "the request timed out before the server answered",
            failure: timed_out_request,
            expected_outcome: (true, "the control server didn't answer within 30 s"),
        },
        SlowAnswerTestCase {
            description: "nothing listened on the server's port",
            failure: refused_connection,
            expected_outcome: (false, "couldn't connect to the control server: "),
        },
        SlowAnswerTestCase {
            description: "the server answered 200 with a page that isn't JSON",
            failure: unreadable_answer,
            expected_outcome: (false, "the control server's answer couldn't be read: "),
        },
        SlowAnswerTestCase {
            description: "a gateway refused the request",
            failure: gateway_refused_request,
            expected_outcome: (false, "API rejected the request with HTTP 502 Bad Gateway"),
        },
    ];
    for test_case in test_cases {
        let error = (test_case.failure)();
        let reason: String = failure_reason(&error);
        assert_eq!(
            (
                slow_answer(&error).is_some(),
                reason.starts_with(test_case.expected_outcome.1)
            ),
            (test_case.expected_outcome.0, true),
            "{}: {reason}",
            test_case.description
        );
    }
}
