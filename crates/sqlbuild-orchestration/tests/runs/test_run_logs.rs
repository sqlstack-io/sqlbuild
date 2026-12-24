//! Run log retention deletes whole worker logs by age or count and keeps runs and their history.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::_helpers::maintenance::retention::prune_run_logs;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::models::{LocationFact, LocationHealth, LocationHealthReport};
use crate::platform::tests::helpers::target_problems;
use crate::runs::models::RunLogRetention;
use crate::runs::tests::helpers::{
    log_pruning_turn_steps, logged_worker, rows, seed_logged_runs, slice_report_at, snapshot,
};
use crate::runs::tests::test_types::{RunLogCostTestCase, RunLogRetentionTestCase};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::problems::types::HostProblems;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

#[test]
fn given_finished_runs_past_age_or_count_when_logs_are_pruned_then_whole_logs_go_and_runs_stay() {
    let test_cases = [
        RunLogRetentionTestCase {
            description: "SQLite: the shared SQL and the kept runs' own SQL stay",
            backend: Backend::Sqlite,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[],
            expectations: "",
            expected_artifacts: 3,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: the shared SQL and the kept runs' own SQL stay",
            backend: Backend::Postgres,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[],
            expectations: "",
            expected_artifacts: 3,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a target copying Recall to its own store keeps its runs by age alone",
            backend: Backend::Sqlite,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[(0, None, 0, None, None)],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a target copying Recall to its own store keeps its runs by age alone",
            backend: Backend::Postgres,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[(0, None, 0, None, None)],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a run the store still lacked when its log went is recorded as lost once",
            backend: Backend::Sqlite,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[(2, Some(480), 0, None, None)],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a run of a target whose every pass failed before counting is lost",
            backend: Backend::Sqlite,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[(
                0,
                None,
                0,
                Some("permission denied for SELECT on invocations"),
                None,
            )],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a pass that reported just after a run ended may not have listed it, so the run is lost when the store breaks",
            backend: Backend::Sqlite,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[
                (0, None, 480 * 60 - 1, None, None),
                (
                    3,
                    Some(480),
                    0,
                    Some("the Recall store is unreachable"),
                    None,
                ),
            ],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a run a pass held after it ended is not lost when the store breaks later",
            backend: Backend::Sqlite,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[
                (0, None, 470 * 60, None, None),
                (
                    3,
                    Some(480),
                    0,
                    Some("the Recall store is unreachable"),
                    None,
                ),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a run the store still lacked when its log went is recorded as lost once",
            backend: Backend::Postgres,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[(2, Some(480), 0, None, None)],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a run of a target whose every pass failed before counting is lost",
            backend: Backend::Postgres,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[(
                0,
                None,
                0,
                Some("permission denied for SELECT on invocations"),
                None,
            )],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a pass that reported just after a run ended may not have listed it, so the run is lost when the store breaks",
            backend: Backend::Postgres,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[
                (0, None, 480 * 60 - 1, None, None),
                (
                    3,
                    Some(480),
                    0,
                    Some("the Recall store is unreachable"),
                    None,
                ),
            ],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a run a pass held after it ended is not lost when the store breaks later",
            backend: Backend::Postgres,
            report_run_log_days: None,
            report_retention_days: None,
            delivery_reports: &[
                (0, None, 470 * 60, None, None),
                (
                    3,
                    Some(480),
                    0,
                    Some("the Recall store is unreachable"),
                    None,
                ),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a pass under 30 days of log retention never read a 20-day-old run near its prune date, so the run is lost when retention drops to 14 days",
            backend: Backend::Sqlite,
            report_run_log_days: Some(30),
            report_retention_days: None,
            delivery_reports: &[(0, None, 0, None, None)],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a location that copied a run while it was recent and has been quiet for 10 days still holds it",
            backend: Backend::Sqlite,
            report_run_log_days: Some(14),
            report_retention_days: None,
            delivery_reports: &[
                (0, None, 479 * 60, None, None),
                (0, None, 10 * 24 * 60, None, None),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a pass under 30 days of log retention never read a 20-day-old run near its prune date, so the run is lost when retention drops to 14 days",
            backend: Backend::Postgres,
            report_run_log_days: Some(30),
            report_retention_days: None,
            delivery_reports: &[(0, None, 0, None, None)],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a location that copied a run while it was recent and has been quiet for 10 days still holds it",
            backend: Backend::Postgres,
            report_run_log_days: Some(14),
            report_retention_days: None,
            delivery_reports: &[
                (0, None, 479 * 60, None, None),
                (0, None, 10 * 24 * 60, None, None),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a run a pass read near its prune date is held when retention reaches it days late",
            backend: Backend::Sqlite,
            report_run_log_days: Some(14),
            report_retention_days: None,
            delivery_reports: &[(0, None, 156 * 60, None, None), (0, None, 0, None, None)],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a location quiet for 10 days since a pass that found a recent run missing loses it",
            backend: Backend::Postgres,
            report_run_log_days: Some(14),
            report_retention_days: None,
            delivery_reports: &[
                (1, Some(480), 479 * 60, None, None),
                (0, None, 10 * 24 * 60, None, None),
            ],
            expectations: "/undelivered",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a location quiet for 10 days keeps a run its store lacked while recent when a later listing copied it in its daily slice",
            backend: Backend::Sqlite,
            report_run_log_days: Some(14),
            report_retention_days: Some(30),
            delivery_reports: &[
                (1, Some(480), 479 * 60, None, None),
                (0, None, 0, None, Some(10)),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "PostgreSQL: a run its store lacked while recent and a daily slice copied yesterday is kept when log retention drops from 30 days to 14",
            backend: Backend::Postgres,
            report_run_log_days: Some(30),
            report_retention_days: Some(30),
            delivery_reports: &[
                (1, Some(480), 479 * 60, None, None),
                (0, None, 0, None, Some(1)),
                (0, None, 0, None, None),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
        RunLogRetentionTestCase {
            description: "SQLite: a run a daily slice copied the day before the server went down for 8 days is kept when retention prunes it at restart",
            backend: Backend::Sqlite,
            report_run_log_days: Some(14),
            report_retention_days: Some(30),
            delivery_reports: &[
                (1, Some(480), 479 * 60, None, None),
                (0, None, 0, None, Some(9)),
                (0, None, 8 * 24 * 60, None, None),
            ],
            expectations: "/delivering",
            expected_artifacts: 4,
            expected_runs: 4,
        },
    ];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration/run_log_retention.json");
    let case: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("run log fixture"))
            .expect("run log case");
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            seed_logged_runs(
                store,
                (location, published.snapshot_id),
                case["ended_hours_ago"].as_array().expect("runs"),
            )
            .await;
            let first_ended: DateTime<Utc> = serde_json::from_value(
                rows(
                    store,
                    "SELECT MIN(ended_at) AS ended_at FROM sqb_runs",
                    Vec::new(),
                )
                .await[0]["ended_at"]
                    .clone(),
            )
            .expect("first run end");
            for (missing, oldest_hours, reported_minutes, error, slice_day) in
                test_case.delivery_reports
            {
                let now = Utc::now();
                let reported_at: DateTime<Utc> =
                    slice_day.map_or(now - TimeDelta::minutes(*reported_minutes), |days_back| {
                        slice_report_at(
                            first_ended,
                            test_case.report_retention_days.unwrap_or_default(),
                            days_back,
                        )
                    });
                report_location_health(
                    store,
                    location,
                    &LocationHealthReport {
                        event_id: Uuid::now_v7(),
                        session_id: Uuid::now_v7(),
                        target: "development".into(),
                        health: LocationHealth::RecallDelivery {
                            missing: *missing,
                            run_log_days: test_case.report_run_log_days,
                            since: test_case
                                .report_retention_days
                                .map(|days| reported_at - TimeDelta::days(days)),
                            oldest_missing_at: oldest_hours
                                .map(|hours| now - TimeDelta::hours(hours) - TimeDelta::minutes(1)),
                            delivered: 0,
                            incomplete: 0,
                            error: error.map(str::to_owned),
                        },
                    },
                )
                .await
                .expect("report Recall delivery");
                let transaction = begin(store, TransactionMode::Write).await.expect("age");
                let (transaction, _) = query(
                    transaction,
                    "UPDATE recall_events SET occurred_at=$1, invocation_id=$2 WHERE storage_id=\
                     (SELECT MAX(storage_id) FROM recall_events WHERE event_type='location_health')",
                    vec![
                        Parameter::Time(reported_at),
                        Parameter::Text(format!("location/{location}/{}", reported_at.date_naive())),
                    ],
                )
                .await
                .expect("aged report");
                commit(transaction).await.expect("commit");
            }
            let expectations: &Value = case
                .pointer(test_case.expectations)
                .expect("case expectations");
            let nodes = "SELECT COUNT(*) AS count FROM sqb_run_nodes";
            let nodes_before = rows(store, nodes, Vec::new()).await;
            let scheduler = "SELECT COUNT(*) AS count FROM recall_events WHERE invocation_id LIKE 'scheduler/%'";
            let scheduler_before = rows(store, scheduler, Vec::new()).await;
            let retention = RunLogRetention::new(
                u16::try_from(case["keep_days"].as_u64().expect("days")).expect("u16"),
                u16::try_from(case["keep_runs"].as_u64().expect("runs")).expect("u16"),
            )
            .expect("retention");

            assert_eq!(
                prune_run_logs(store, retention).await.expect("prune") as u64,
                expectations["expected_pruned"].as_u64().expect("pruned"),
                "{}",
                test_case.description
            );
            let mut expected: Vec<Value> = expectations["expected_logged_runs"]
                .as_array()
                .expect("logged")
                .iter()
                .map(|index| logged_worker(u128::from(index.as_u64().expect("index"))))
                .flat_map(|worker| [json!(format!("{worker}/session")), json!(worker)])
                .collect();
            expected.sort_by_key(ToString::to_string);
            let stored: Vec<Value> = rows(
                store,
                "SELECT invocation_id FROM recall_output UNION SELECT invocation_id FROM recall_events \
                 WHERE invocation_id LIKE 'worker/%' UNION SELECT invocation_id FROM recall_artifact_refs \
                 ORDER BY invocation_id",
                Vec::new(),
            )
            .await
            .into_iter()
            .map(|row| row["invocation_id"].clone())
            .collect();
            assert_eq!(
                stored, expected,
                "{}: only the kept runs' logs remain, nested sessions included",
                test_case.description
            );
            assert_eq!(
                rows(
                    store,
                    "SELECT COUNT(*) AS count FROM recall_artifacts",
                    Vec::new()
                )
                .await[0]["count"],
                json!(test_case.expected_artifacts),
                "{}",
                test_case.description
            );
            assert_eq!(
                rows(store, scheduler, Vec::new()).await,
                scheduler_before,
                "{}: the scheduler's run history stays",
                test_case.description
            );
            assert_eq!(
                rows(store, "SELECT COUNT(*) AS count FROM sqb_runs", Vec::new()).await[0]["count"],
                json!(test_case.expected_runs),
                "{}",
                test_case.description
            );
            assert_eq!(
                rows(store, nodes, Vec::new()).await,
                nodes_before,
                "{}: node results stay",
                test_case.description
            );
            assert_eq!(
                prune_run_logs(store, retention).await.expect("repeat"),
                0,
                "{}: a repeated pass finds nothing",
                test_case.description
            );
            let lost = "SELECT COUNT(*) AS count FROM recall_events WHERE producer='platform' \
                        AND event_type='platform_recall_run_lost'";
            assert_eq!(
                rows(store, lost, Vec::new()).await[0]["count"],
                expectations["expected_lost_runs"],
                "{}: each lost run is recorded once, a repeated pass included",
                test_case.description
            );
            let (transaction, problems) = target_problems(
                begin(store, TransactionMode::Read).await.expect("read"),
                (location, "development"),
                retention,
            )
            .await
            .expect("problems");
            commit(transaction).await.expect("commit");
            assert_eq!(
                (
                    problems
                        .recall_losses
                        .iter()
                        .map(|loss| loss.runs)
                        .sum::<u64>(),
                    problems.facts().contains(&LocationFact::RecallRunsLost),
                ),
                (
                    expectations["expected_lost_runs"].as_u64().expect("lost"),
                    expectations["expected_lost_runs"] != json!(0),
                ),
                "{}: the problem counts the recorded losses",
                test_case.description
            );
            assert!(
                RunLogRetention::new(0, 1).is_err() && RunLogRetention::new(1, 0).is_err(),
                "{}: retention keeps at least one day and one run",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_60_or_240_finished_runs_when_pruning_their_logs_then_no_pruning_writer_turn_costs_more_with_the_longer_history()
 {
    let test_cases = [RunLogCostTestCase {
        description: "SQLite keeping the newest 20 logs",
        history: (60, 240),
        expected_most_growth_percent: 125,
        expected_pruned: 5,
    }];
    for test_case in test_cases {
        let ((few, few_pruned), (many, many_pruned)) = run(async {
            (
                log_pruning_turn_steps(test_case.history.0).await,
                log_pruning_turn_steps(test_case.history.1).await,
            )
        });
        assert_eq!(
            (few_pruned, many_pruned),
            (test_case.expected_pruned, test_case.expected_pruned),
            "{}: each prunes the logs past the newest 20",
            test_case.description
        );
        let growth = many * 100 / few.max(1);
        assert!(
            growth <= test_case.expected_most_growth_percent,
            "{}: the costliest pruning turn took {many} VM steps with {} finished runs and {few} with {}, {growth}%",
            test_case.description,
            test_case.history.1,
            test_case.history.0
        );
    }
}
