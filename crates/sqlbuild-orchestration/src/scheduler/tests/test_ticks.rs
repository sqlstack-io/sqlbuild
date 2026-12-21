use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use chrono::DateTime;
use uuid::Uuid;

use crate::scheduler::tests::helpers::{
    covered_seconds, request_seconds, skipped_seconds, state, time,
};
use crate::scheduler::tests::test_types::{CronCatchUpTestCase, TickTestCase};
use dagnet_control::scheduler::constants::MISSED_COUNT_LIMIT;
use dagnet_control::scheduler::main::plan_ticks::plan_ticks;
use dagnet_control::scheduler::models::Schedule;
use dagnet_control::scheduler::models::TickState;
use dagnet_server::declarations::models::TriggerDefinition;
use dagnet_server::scheduler::models::TriggerStatus;

/// Counting years of per-minute times stops at the limit well inside one scheduler cycle.
const MISSED_COUNT_BUDGET: Duration = Duration::from_secs(2);

#[test]
fn given_durable_schedule_state_when_time_advances_then_decisions_preserve_due_ticks() {
    let test_cases = [
        TickTestCase {
            description: "catch-up requests only the latest missed time and records the earlier ones it folds in",
            due_seconds: vec![30, 10, 20, 10, 40],
            last_second: None,
            now_second: 30,
            active: false,
            running: false,
            expected_requests: vec![30],
            expected_covered: vec![],
            expected_skipped: vec![],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: Some((3, 10, 20)),
        },
        TickTestCase {
            description: "one due time evaluated late folds nothing in",
            due_seconds: vec![10, 20, 30, 40],
            last_second: Some(20),
            now_second: 39,
            active: false,
            running: false,
            expected_requests: vec![30],
            expected_covered: vec![],
            expected_skipped: vec![],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: None,
        },
        TickTestCase {
            description: "the latest missed time is covered by the already waiting run",
            due_seconds: vec![10, 20, 30, 40],
            last_second: Some(10),
            now_second: 30,
            active: true,
            running: false,
            expected_requests: vec![],
            expected_covered: vec![30],
            expected_skipped: vec![],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: Some((2, 20, 20)),
        },
        TickTestCase {
            description: "a backward clock jump cannot move the durable cursor backward",
            due_seconds: vec![10, 20, 30, 40],
            last_second: Some(30),
            now_second: 20,
            active: false,
            running: false,
            expected_requests: vec![],
            expected_covered: vec![],
            expected_skipped: vec![],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: None,
        },
        TickTestCase {
            description: "an on-time tick of a skip job yields to its running run",
            due_seconds: vec![10, 20, 30, 40],
            last_second: Some(20),
            now_second: 30,
            active: false,
            running: true,
            expected_requests: vec![],
            expected_covered: vec![],
            expected_skipped: vec![30],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: None,
        },
        TickTestCase {
            description: "a catch-up tick that collapsed missed times still queues while a skip job runs",
            due_seconds: vec![10, 20, 30, 40],
            last_second: Some(10),
            now_second: 30,
            active: false,
            running: true,
            expected_requests: vec![30],
            expected_covered: vec![],
            expected_skipped: vec![],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: Some((2, 20, 20)),
        },
        TickTestCase {
            description: "a waiting run covers the tick before a running run can skip it",
            due_seconds: vec![10, 20, 30, 40],
            last_second: Some(20),
            now_second: 30,
            active: true,
            running: true,
            expected_requests: vec![],
            expected_covered: vec![30],
            expected_skipped: vec![],
            expected_last: Some(30),
            expected_next: Some(40),
            expected_missed: None,
        },
    ];
    for test_case in test_cases {
        let (trigger, input) = state(&test_case);
        let plan = plan_ticks(&trigger.schedule, &input, time(test_case.now_second))
            .expect("plan valid schedule");
        assert_eq!(
            request_seconds(&plan),
            test_case.expected_requests,
            "{}",
            test_case.description
        );
        assert_eq!(
            covered_seconds(&plan),
            test_case.expected_covered,
            "{}",
            test_case.description
        );
        assert_eq!(
            skipped_seconds(&plan),
            test_case.expected_skipped,
            "{}",
            test_case.description
        );
        assert_eq!(
            plan.actions
                .iter()
                .find_map(|action| action.missed)
                .map(|missed| (
                    missed.count,
                    missed.first.timestamp(),
                    missed.last.timestamp()
                )),
            test_case.expected_missed,
            "{}",
            test_case.description
        );
        assert_eq!(
            plan.last_tick_for.map(|time| time.timestamp()),
            test_case.expected_last
        );
        assert_eq!(
            plan.next_due_at.map(|time| time.timestamp()),
            test_case.expected_next
        );
        let retried = plan_ticks(&trigger.schedule, &input, time(test_case.now_second))
            .expect("retry schedule");
        assert_eq!(
            plan, retried,
            "a retry has exactly the same deterministic tick and run IDs"
        );
        let tick_ids: std::collections::BTreeSet<_> =
            plan.actions.iter().map(|action| action.tick_id).collect();
        assert_eq!(
            tick_ids.len(),
            test_case.expected_requests.len()
                + test_case.expected_covered.len()
                + test_case.expected_skipped.len()
        );
        let advanced = dagnet_control::scheduler::models::TickState {
            last_tick_for: plan.last_tick_for,
            ..input
        };
        let second = plan_ticks(&trigger.schedule, &advanced, time(test_case.now_second))
            .expect("plan from committed cursor");
        assert!(second.actions.iter().all(|next| {
            plan.actions
                .iter()
                .all(|before| before.tick_id != next.tick_id)
        }));
    }
}

#[test]
fn given_a_cron_schedule_when_a_gap_folds_due_times_then_the_catch_up_tick_counts_them_up_to_the_limit()
 {
    let utc = |text: &str| DateTime::parse_from_rfc3339(text).expect("time").to_utc();
    let test_cases = [
        CronCatchUpTestCase {
            description: "a three-and-a-half hour gap in a per-minute schedule",
            expression: "* * * * *",
            last_tick_for: "2026-03-01T00:00:00Z",
            now: "2026-03-01T03:30:20Z",
            expected_tick: "2026-03-01T03:30:00Z",
            expected_missed: Some((210, "2026-03-01T00:01:00Z", "2026-03-01T03:29:00Z")),
        },
        CronCatchUpTestCase {
            description: "an hourly schedule evaluated four hours late",
            expression: "0 * * * *",
            last_tick_for: "2026-03-01T02:00:00Z",
            now: "2026-03-01T06:10:00Z",
            expected_tick: "2026-03-01T06:00:00Z",
            expected_missed: Some((4, "2026-03-01T03:00:00Z", "2026-03-01T05:00:00Z")),
        },
        CronCatchUpTestCase {
            description: "an hourly schedule evaluated fifty minutes late folds nothing in",
            expression: "0 * * * *",
            last_tick_for: "2026-03-01T02:00:00Z",
            now: "2026-03-01T03:50:00Z",
            expected_tick: "2026-03-01T03:00:00Z",
            expected_missed: None,
        },
        CronCatchUpTestCase {
            description: "a cursor ten years back on a per-minute schedule stops counting past the limit",
            expression: "* * * * *",
            last_tick_for: "2016-03-01T00:00:00Z",
            now: "2026-03-01T00:00:30Z",
            expected_tick: "2026-03-01T00:00:00Z",
            expected_missed: Some((
                MISSED_COUNT_LIMIT as i64 + 1,
                "2016-03-01T00:01:00Z",
                "2026-02-28T23:59:00Z",
            )),
        },
    ];
    for test_case in test_cases {
        let trigger = TriggerDefinition {
            description: "orders".into(),
            job_key: "orders".into(),
            schedule: Schedule::Cron {
                expression: test_case.expression.into(),
                timezone: "UTC".into(),
            },
            starts_at: None,
            default_status: TriggerStatus::Running,
            targets: BTreeSet::new(),
            declared_at: None,
        };
        let state = TickState {
            trigger_id: Uuid::from_u128(19),
            started_at: utc("2010-01-01T00:00:00Z"),
            last_tick_for: Some(utc(test_case.last_tick_for)),
            waiting_run: None,
            active_run: None,
        };
        let started = Instant::now();
        let plan = plan_ticks(&trigger.schedule, &state, utc(test_case.now)).expect("plan cron");
        let elapsed = started.elapsed();
        assert!(
            elapsed < MISSED_COUNT_BUDGET,
            "{}: took {elapsed:?}",
            test_case.description
        );
        let [action] = plan.actions.as_slice() else {
            panic!(
                "{}: one tick, got {:?}",
                test_case.description, plan.actions
            );
        };
        assert_eq!(
            action.scheduled_for,
            utc(test_case.expected_tick),
            "{}",
            test_case.description
        );
        assert_eq!(
            action
                .missed
                .map(|missed| (missed.count, missed.first, missed.last)),
            test_case
                .expected_missed
                .map(|(count, first, last)| (count, utc(first), utc(last))),
            "{}",
            test_case.description
        );
    }
}
