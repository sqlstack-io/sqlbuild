//! A job group ends in statements that do not grow with its number of nodes, and stores each node as its members left it.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::control_store::constants::SQLBUILD_STORE_HOST;
use crate::control_store::tests::store_helpers::{
    close_test_store, in_own_process, open_test_store, open_test_store_with, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_core::runs::models::NodeOutcome;
use crate::runs::models::RunChange;
use crate::runs::tests::group_finish_helpers::{
    end_cancelling, end_reporting, end_wide_group, end_with_a_finished_group_node, member_finished,
    node_finished, summary, wide_node,
};
use crate::runs::tests::test_types::{
    FinishedGroupNodeTestCase, GroupCancelTestCase, GroupFinishCostTestCase,
    GroupFinishRowsTestCase, WideGroupEnd,
};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::constants::{WRITER_HOLD_BUDGET, WRITER_STATEMENT_BUDGET};
use dagnet_store::store::models::StoreHost;

#[test]
fn given_a_group_of_50_or_5000_nodes_when_it_ends_then_the_scheduler_issues_the_same_statements_in_writer_turns_that_grow_linearly()
 {
    let test_cases = [
        GroupFinishCostTestCase {
            description: "SQLite: every member succeeds",
            backend: Backend::Sqlite,
            seed: (NodeOutcome::Success, RunOutcome::Success),
            wide_runs: 1,
            expected_group: RunStatus::Success,
            expected_wide_status: "success",
            expected_most_step_growth: 200,
            rounds: 1,
        },
        GroupFinishCostTestCase {
            description: "SQLite: the seed fails, so every node of the wide member is skipped",
            backend: Backend::Sqlite,
            seed: (NodeOutcome::Failed, RunOutcome::Failed),
            wide_runs: 0,
            expected_group: RunStatus::Failed,
            expected_wide_status: "skipped",
            expected_most_step_growth: 200,
            rounds: 1,
        },
        GroupFinishCostTestCase {
            description: "PostgreSQL: every member succeeds",
            backend: Backend::Postgres,
            seed: (NodeOutcome::Success, RunOutcome::Success),
            wide_runs: 1,
            expected_group: RunStatus::Success,
            expected_wide_status: "success",
            expected_most_step_growth: 200,
            rounds: 3,
        },
        GroupFinishCostTestCase {
            description: "PostgreSQL: the seed fails, so every node of the wide member is skipped",
            backend: Backend::Postgres,
            seed: (NodeOutcome::Failed, RunOutcome::Failed),
            wide_runs: 0,
            expected_group: RunStatus::Failed,
            expected_wide_status: "skipped",
            expected_most_step_growth: 200,
            rounds: 3,
        },
    ];
    let widths: [usize; 2] = [50, 5000];
    let end_group = |test_case: &GroupFinishCostTestCase, width: usize| {
        run(async {
            let fixture = open_test_store_with(
                test_case.backend,
                StoreHost {
                    stop_over_budget: |writer| {
                        writer.statements.load(Ordering::Relaxed) > WRITER_STATEMENT_BUDGET
                    },
                    ..SQLBUILD_STORE_HOST
                },
            )
            .await
            .expect("required backend");
            migrate_store(&fixture.store).await.expect("migrate");
            let wide_end =
                end_wide_group(&fixture.store, width, (test_case.seed, test_case.wide_runs)).await;
            close_test_store(fixture).await;
            wide_end
        })
    };
    let measured: Vec<[Vec<WideGroupEnd>; 2]> = in_own_process(
        concat!(
            module_path!(),
            "::given_a_group_of_50_or_5000_nodes_when_it_ends_then_the_scheduler_issues_the_same_statements_in_writer_turns_that_grow_linearly"
        ),
        || {
            Some(
                test_cases
                    .iter()
                    .map(|test_case| {
                        let mut ends: [Vec<WideGroupEnd>; 2] = [Vec::new(), Vec::new()];
                        for _ in 0..test_case.rounds {
                            for (index, width) in widths.into_iter().enumerate() {
                                ends[index].push(end_group(test_case, width));
                            }
                        }
                        ends
                    })
                    .collect(),
            )
        },
    )
    .expect("the group-finish cost test needs PostgreSQL");
    let mut measured = measured.into_iter();
    for test_case in &test_cases {
        let [narrow_ends, wide_ends] = measured.next().expect("one measurement per case");
        for (width, ends) in widths.into_iter().zip([&narrow_ends, &wide_ends]) {
            for wide_end in ends {
                assert_eq!(
                    wide_end.status, test_case.expected_group,
                    "{}: {width} nodes",
                    test_case.description
                );
                assert_eq!(
                    wide_end.wide_counts,
                    BTreeMap::from([(
                        test_case.expected_wide_status.to_owned(),
                        i64::try_from(width).expect("width")
                    )]),
                    "{}: the wide member's counts at {width} nodes",
                    test_case.description
                );
                assert_eq!(
                    wide_end.recorded_skips,
                    usize::try_from(
                        wide_end
                            .wide_counts
                            .get("skipped")
                            .copied()
                            .unwrap_or_default()
                    )
                    .expect("count"),
                    "{}: each skipped node names the seed and stores its end and finish",
                    test_case.description
                );
                assert!(
                    wide_end
                        .writer_cpu
                        .is_some_and(|cpu| cpu <= WRITER_HOLD_BUDGET),
                    "{}: at {width} nodes the writers that ended the group used {:?} of CPU time holding the lock",
                    test_case.description,
                    wide_end.writer_cpu
                );
                assert!(wide_end.writer_turn.0 <= 50, "{:?}", wide_end.writer_turn);
            }
        }
        // SQLite does all its work in this process, which the CPU time counts. PostgreSQL does part of it in the server, so its median hold may grow no more than its VM steps may: the widths alternate, so load on the machine falls on both alike. Linear work grows about 100 times and measured holds grow 20 to 65 times, so this catches server work that grows faster than linearly but not a linear slowdown of up to a few times; a fixed hold limit would catch that too, but a busy runner exceeds any such limit (PostgreSQL held 2.3 to 2.9 s for 0.5 to 0.7 s of CPU on one shared core).
        let median_hold = |ends: &[WideGroupEnd]| {
            let mut held: Vec<Duration> = ends.iter().map(|end| end.writer_held).collect();
            held.sort();
            held[held.len() / 2]
        };
        let (narrow_hold, wide_hold) = (median_hold(&narrow_ends), median_hold(&wide_ends));
        assert!(
            !matches!(test_case.backend, Backend::Postgres)
                || wide_hold
                    <= narrow_hold
                        * u32::try_from(test_case.expected_most_step_growth).expect("growth"),
            "{}: the writers that ended the group held the lock for {wide_hold:?} at 5,000 nodes and {narrow_hold:?} at 50",
            test_case.description
        );
        for (narrow_end, wide_end) in narrow_ends.iter().zip(&wide_ends) {
            let (narrow, (narrow_turn, narrow_steps)) =
                (narrow_end.statements, narrow_end.writer_turn);
            let (wide, (wide_turn, wide_steps)) = (wide_end.statements, wide_end.writer_turn);
            assert_eq!(
                (narrow, wide, wide_turn),
                (narrow, narrow, narrow_turn),
                "{}: ending 50 nodes and ending 5,000 issue the same statements, and the same in its costliest writer turn",
                test_case.description
            );
            assert!(
                wide_steps <= narrow_steps * test_case.expected_most_step_growth,
                "{}: the costliest writer turn took {wide_steps} SQLite VM steps for 5,000 nodes and {narrow_steps} for 50",
                test_case.description
            );
        }
    }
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
        GroupCancelTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            reports: reports(),
            expected_summary: expected(),
            expected_member_asked: true,
        },
        GroupCancelTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            reports: reports(),
            expected_summary: expected(),
            expected_member_asked: true,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            migrate_store(&fixture.store).await.expect("migrate");
            let (ended, asked) = end_cancelling(&fixture.store, test_case.reports).await;
            assert_eq!(
                (asked, ended),
                (test_case.expected_member_asked, test_case.expected_summary),
                "{}: the cancelled group asks its running member to cancel, then ends as its members left it",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_group_node_that_already_ended_when_the_scheduler_ends_the_group_then_it_refuses_and_changes_nothing()
 {
    let expected_statuses = || {
        [
            ("seed", "pending"),
            ("wide_0000", "pending"),
            ("wide_0001", "pending"),
            ("wide_0002", "success"),
            ("wide_0003", "pending"),
        ]
        .map(|(node, status)| (node.to_owned(), status.to_owned()))
        .to_vec()
    };
    let expected_refusal =
        "invalid control-plane data: node change is inconsistent with its current outcome";
    let test_cases = [
        FinishedGroupNodeTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_refusal,
            expected_group: RunStatus::Running,
            expected_statuses: expected_statuses(),
        },
        FinishedGroupNodeTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_refusal,
            expected_group: RunStatus::Running,
            expected_statuses: expected_statuses(),
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            migrate_store(&fixture.store).await.expect("migrate");
            let ended = end_with_a_finished_group_node(&fixture.store).await;
            assert_eq!(
                ended,
                (
                    test_case.expected_refusal.to_owned(),
                    test_case.expected_group,
                    test_case.expected_statuses
                ),
                "{}",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
