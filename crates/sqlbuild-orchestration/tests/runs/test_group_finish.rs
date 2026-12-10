//! A job group ends in statements that do not grow with its number of nodes, and stores each node as its members left it.

use std::time::Duration;

use crate::runs::models::{NodeOutcome, RunChange, RunOutcome, RunStatus};
use crate::runs::tests::group_finish_helpers::{
    end_cancelling, end_reporting, end_wide_group, member_finished, node_finished, summary,
    wide_node,
};
use crate::runs::tests::test_types::{GroupFinishCostTestCase, GroupFinishRowsTestCase};
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_group_of_50_or_5000_nodes_when_it_ends_then_the_scheduler_issues_the_same_statements_and_ends_it_in_seconds()
 {
    let test_cases = [
        GroupFinishCostTestCase {
            description: "SQLite: every member succeeds",
            backend: Backend::Sqlite,
            seed: (NodeOutcome::Success, RunOutcome::Success),
            wide_runs: 1,
            expected_group: RunStatus::Success,
            expected_within: Duration::from_secs(5),
        },
        GroupFinishCostTestCase {
            description: "SQLite: the seed fails, so every node of the wide member is skipped",
            backend: Backend::Sqlite,
            seed: (NodeOutcome::Failed, RunOutcome::Failed),
            wide_runs: 0,
            expected_group: RunStatus::Failed,
            expected_within: Duration::from_secs(5),
        },
        GroupFinishCostTestCase {
            description: "PostgreSQL: every member succeeds",
            backend: Backend::Postgres,
            seed: (NodeOutcome::Success, RunOutcome::Success),
            wide_runs: 1,
            expected_group: RunStatus::Success,
            expected_within: Duration::from_secs(5),
        },
        GroupFinishCostTestCase {
            description: "PostgreSQL: the seed fails, so every node of the wide member is skipped",
            backend: Backend::Postgres,
            seed: (NodeOutcome::Failed, RunOutcome::Failed),
            wide_runs: 0,
            expected_group: RunStatus::Failed,
            expected_within: Duration::from_secs(5),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let mut ended: Vec<(usize, Duration)> = Vec::new();
        for width in [50, 5000] {
            let (status, statements, elapsed) = run(async {
                let fixture = open_test_store(test_case.backend)
                    .await
                    .expect("required backend");
                migrate_store(&fixture.store).await.expect("migrate");
                let ended =
                    end_wide_group(&fixture.store, width, (test_case.seed, test_case.wide_runs))
                        .await;
                close_test_store(fixture).await;
                ended
            });
            assert_eq!(
                status, test_case.expected_group,
                "{}: {width} nodes",
                test_case.description
            );
            ended.push((statements, elapsed));
        }
        let [(narrow, _), (wide, elapsed)] = ended[..] else {
            panic!("{}: both widths end", test_case.description);
        };
        assert_eq!(
            (narrow, wide),
            (narrow, narrow),
            "{}: ending 50 nodes and ending 5,000 issue the same statements",
            test_case.description
        );
        assert!(
            elapsed <= test_case.expected_within,
            "{}: the scheduler took {elapsed:?} to end 5,000 nodes",
            test_case.description
        );
        completed += 1;
    }
    assert_eq!(completed, 4, "every case runs on both backends");
}

#[test]
fn given_a_member_that_ended_every_kind_of_node_when_the_group_ends_then_its_nodes_and_counts_are_the_members()
 {
    let reports = || {
        vec![
            RunChange::Started,
            node_finished(
                &wide_node(0),
                (NodeOutcome::Success, Some(3)),
                (None, None, None),
                None,
            ),
            node_finished(
                &wide_node(1),
                (NodeOutcome::Failed, None),
                (
                    Some("42S02"),
                    Some("relation orders_raw is missing"),
                    Some("post_hook"),
                ),
                None,
            ),
            node_finished(
                &wide_node(2),
                (NodeOutcome::Skipped, None),
                (None, None, None),
                Some("wide_0001"),
            ),
            node_finished(
                &wide_node(3),
                (NodeOutcome::Warn, Some(2)),
                (None, None, None),
                None,
            ),
            member_finished(RunOutcome::Failed),
        ]
    };
    let expected = || {
        summary(
            RunStatus::Failed,
            ["success", "failed", "skipped", "warn"],
            (Some("relation orders_raw is missing"), Some("post_hook")),
        )
    };
    let test_cases = [
        GroupFinishRowsTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            reports: reports(),
            expected_summary: expected(),
        },
        GroupFinishRowsTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            reports: reports(),
            expected_summary: expected(),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            migrate_store(&fixture.store).await.expect("migrate");
            let ended = end_reporting(&fixture.store, test_case.reports).await;
            assert_eq!(
                ended, test_case.expected_summary,
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_group_cancelled_while_a_member_runs_when_it_ends_then_its_nodes_and_counts_are_the_members()
 {
    let reports = || {
        vec![
            RunChange::Started,
            node_finished(
                &wide_node(0),
                (NodeOutcome::Success, Some(3)),
                (None, None, None),
                None,
            ),
            RunChange::NodeStarted {
                node_key: wide_node(1),
            },
        ]
    };
    let expected = || {
        summary(
            RunStatus::Cancelled,
            ["success", "cancelled", "cancelled", "cancelled"],
            (None, None),
        )
    };
    let test_cases = [
        GroupFinishRowsTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            reports: reports(),
            expected_summary: expected(),
        },
        GroupFinishRowsTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            reports: reports(),
            expected_summary: expected(),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            migrate_store(&fixture.store).await.expect("migrate");
            let ended = end_cancelling(&fixture.store, test_case.reports).await;
            assert_eq!(
                ended, test_case.expected_summary,
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
