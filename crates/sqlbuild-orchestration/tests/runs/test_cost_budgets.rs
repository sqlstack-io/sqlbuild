//! Each scheduler step and heavy write on a job group issues the same store statements, decodes the same node definitions, and holds the writer lock briefly, at 50 nodes and at 5,000.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::runs::tests::cost_budget_helpers::{
    batch_turn_costs, group_request_statements, interrupted_unreadable_group,
    locked_unreadable_group, member_turn_costs, publication_statements, step_costs,
    unreadable_group_turn,
};
use crate::runs::tests::test_types::{
    BatchTurnCostTestCase, CostBudgetTestCase, GroupQueueCostTestCase,
    InterruptedUnreadableGroupTestCase, LockedParentTestCase, MemberTurnCost,
    MemberTurnCostTestCase, PublicationBytesTestCase, StepCost, UnreadableGroupCostTestCase,
};

/// The steps held to a budget. A step that grows with the group joins with the change that makes it flat.
const STEPS: &[&str] = &[
    "admit the group",
    "advance a group with a queued member retry",
    "cancel a queued member",
    "cancel the group",
    "publish the group",
    "request a group run",
    "retry a member",
];

#[test]
fn given_a_group_of_50_or_5000_nodes_when_each_step_runs_then_it_issues_the_same_statements_decodes_the_same_nodes_and_holds_the_writer_lock_briefly()
 {
    let test_cases = [
        CostBudgetTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_steps: STEPS,
            expected_hold_within: WORK_PROGRESS_INTERVAL,
        },
        CostBudgetTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_steps: STEPS,
            expected_hold_within: WORK_PROGRESS_INTERVAL,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let (narrow, wide) = run(async {
            (
                step_costs(test_case.backend, 50).await,
                step_costs(test_case.backend, 5000).await,
            )
        });
        let budgeted =
            |costs: BTreeMap<&'static str, StepCost>| -> BTreeMap<&'static str, StepCost> {
                costs
                    .into_iter()
                    .filter(|(step, _)| test_case.expected_steps.contains(step))
                    .collect()
            };
        let (narrow, wide) = (budgeted(narrow), budgeted(wide));
        let statements =
            |costs: &BTreeMap<&'static str, StepCost>| -> BTreeMap<&'static str, usize> {
                costs
                    .iter()
                    .map(|(step, cost)| (*step, cost.statements))
                    .collect()
            };
        assert_eq!(
            wide.keys().copied().collect::<Vec<_>>(),
            test_case.expected_steps,
            "{}: every budgeted step is measured",
            test_case.description
        );
        let slow: Vec<(&str, Duration)> = wide
            .iter()
            .map(|(step, cost)| (*step, cost.hold))
            .filter(|(_, hold)| *hold > test_case.expected_hold_within)
            .collect();
        assert_eq!(
            slow,
            Vec::<(&str, Duration)>::new(),
            "{}: no step holds the writer lock longer than a location's progress interval",
            test_case.description
        );
        assert_eq!(
            statements(&wide),
            statements(&narrow),
            "{}: each step issues the statements at 5,000 nodes it issues at 50",
            test_case.description
        );
        let decoded = |costs: &BTreeMap<&'static str, StepCost>| -> BTreeMap<&'static str, usize> {
            costs
                .iter()
                .map(|(step, cost)| (*step, cost.decoded))
                .collect()
        };
        assert_eq!(
            decoded(&wide),
            decoded(&narrow),
            "{}: each step decodes the node definitions at 5,000 nodes it decodes at 50",
            test_case.description
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_worker_batch_of_50_or_500_node_results_when_the_server_applies_it_then_each_writer_turn_costs_the_same_keeps_their_order_and_a_resent_batch_is_stored_once()
 {
    let test_cases = [
        BatchTurnCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            batches: (50, 500),
            expected_stored: true,
            expected_new_on_retry: 0,
            expected_ordered: true,
        },
        BatchTurnCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            batches: (50, 500),
            expected_stored: true,
            expected_new_on_retry: 0,
            expected_ordered: true,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let (few, many, ordered) = run(batch_turn_costs(test_case.backend, test_case.batches));
        assert_eq!(
            ordered, test_case.expected_ordered,
            "{}: a batch longer than a writer turn keeps its changes' times in order",
            test_case.description
        );
        assert_eq!(
            many.statements_per_turn, few.statements_per_turn,
            "{}: a writer turn of a 500-change batch issues the statements one of a 50-change batch does",
            test_case.description
        );
        for cost in [&few, &many] {
            assert_eq!(
                (cost.stored, cost.new_on_retry),
                (test_case.expected_stored, test_case.expected_new_on_retry),
                "{}: the batch stores every node result, and sent again stores nothing new",
                test_case.description
            );
        }
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_group_of_10_or_100_queued_members_when_its_snapshot_becomes_unreadable_then_no_writer_turn_failing_it_issues_more_statements_and_every_member_ends()
 {
    let test_cases = [
        UnreadableGroupCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            members: (10, 100),
            expected_added_statements: 0,
            expected_member_status: "job cancelled",
            expected_group_status: "group failed",
        },
        UnreadableGroupCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            members: (10, 100),
            expected_added_statements: 0,
            expected_member_status: "job cancelled",
            expected_group_status: "group failed",
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let ((few, few_ended), (many, many_ended)) = run(async {
            (
                unreadable_group_turn(test_case.backend, test_case.members.0).await,
                unreadable_group_turn(test_case.backend, test_case.members.1).await,
            )
        });
        assert!(
            few.max(many) <= 50,
            "{}: {few}, {many}",
            test_case.description
        );
        assert_eq!(
            many.saturating_sub(few),
            test_case.expected_added_statements,
            "{}: the costliest writer turn failing a group of {} members issues no more statements than one of {} does",
            test_case.description,
            test_case.members.1,
            test_case.members.0
        );
        for (members, ended) in [
            (test_case.members.0, few_ended),
            (test_case.members.1, many_ended),
        ] {
            assert_eq!(
                ended,
                BTreeMap::from([
                    (test_case.expected_group_status.to_owned(), 1),
                    (test_case.expected_member_status.to_owned(), members),
                ]),
                "{}: every one of {members} members ends and the group fails",
                test_case.description
            );
        }
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_locked_unreadable_parent_when_cancellation_ends_then_the_next_pass_fails_it_after_unlock()
 {
    let test_cases = [LockedParentTestCase {
        description: "PostgreSQL parent locked after the last cancellation",
        expected_locked: [("group running", 1), ("job cancelled", 1)],
        expected_resumed: [("group failed", 1), ("job cancelled", 1)],
    }];
    for test_case in test_cases {
        let (skipped, resumed) = run(locked_unreadable_group());
        let owned = |(status, count): (&str, usize)| (status.to_owned(), count);
        assert_eq!(
            skipped,
            BTreeMap::from(test_case.expected_locked.map(owned)),
            "{}: skip the locked parent",
            test_case.description
        );
        assert_eq!(
            resumed,
            BTreeMap::from(test_case.expected_resumed.map(owned)),
            "{}: fail the parent after unlock",
            test_case.description
        );
    }
}

#[test]
fn given_an_unreadable_group_of_100_members_when_the_scheduler_stops_after_one_page_then_the_next_pass_ends_every_member_without_launching_one_and_fails_the_group()
 {
    let test_cases = [
        InterruptedUnreadableGroupTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            members: 100,
            expected_more: true,
            expected_stopped: &[
                ("group running", 1),
                ("job cancelled", 1),
                ("job queued", 99),
            ],
            expected_resumed: &[("group failed", 1), ("job cancelled", 100)],
            expected_claimed: false,
        },
        InterruptedUnreadableGroupTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            members: 100,
            expected_more: true,
            expected_stopped: &[
                ("group running", 1),
                ("job cancelled", 1),
                ("job queued", 99),
            ],
            expected_resumed: &[("group failed", 1), ("job cancelled", 100)],
            expected_claimed: false,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let ((stopped, more), (resumed, claimed)) = run(interrupted_unreadable_group(
            test_case.backend,
            test_case.members,
        ));
        let expected = |statuses: &[(&str, usize)]| -> BTreeMap<String, usize> {
            statuses
                .iter()
                .map(|(status, runs)| ((*status).to_owned(), *runs))
                .collect()
        };
        assert_eq!(
            more, test_case.expected_more,
            "{}: one page leaves members for another turn",
            test_case.description
        );
        assert_eq!(
            stopped,
            expected(test_case.expected_stopped),
            "{}: after one page the other members wait",
            test_case.description
        );
        assert_eq!(
            resumed,
            expected(test_case.expected_resumed),
            "{}: the next pass ends every member and fails the group",
            test_case.description
        );
        assert_eq!(
            claimed, test_case.expected_claimed,
            "{}: no member launches",
            test_case.description
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_a_group_of_10_or_100_members_when_a_cancel_or_a_failed_seed_ends_them_then_each_writer_turn_reads_the_same_rows_and_one_pass_ends_every_member()
 {
    let test_cases = [
        MemberTurnCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            members: (10, 100),
            expected_every_member_ended: true,
        },
        MemberTurnCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            members: (10, 100),
            expected_every_member_ended: true,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let (few, many) = run(async {
            (
                member_turn_costs(test_case.backend, test_case.members.0).await,
                member_turn_costs(test_case.backend, test_case.members.1).await,
            )
        });
        for (step, cost) in &many {
            assert!(
                cost.statements <= 50,
                "{step}: {} statements",
                cost.statements
            );
        }
        let reads = |costs: &BTreeMap<&'static str, MemberTurnCost>| -> BTreeMap<
            &'static str,
            (usize, usize),
        > {
            costs
                .iter()
                .map(|(step, cost)| (*step, (cost.statements, cost.rows)))
                .collect()
        };
        assert_eq!(
            reads(&many),
            reads(&few),
            "{}: a writer turn issues the statements and reads the rows with 100 members it does with 10",
            test_case.description
        );
        let ended = |costs: &BTreeMap<&'static str, MemberTurnCost>| -> Vec<(&'static str, bool)> {
            costs
                .iter()
                .map(|(step, cost)| (*step, cost.every_member_ended))
                .collect()
        };
        for costs in [&few, &many] {
            assert_eq!(
                ended(costs),
                vec![
                    (
                        "cancel the group's members",
                        test_case.expected_every_member_ended
                    ),
                    (
                        "skip the members of a failed seed",
                        test_case.expected_every_member_ended
                    )
                ],
                "{}: the scheduler's next pass ends every member the turn left",
                test_case.description
            );
        }
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}

#[test]
fn given_bodies_larger_than_one_statement_takes_when_published_then_they_split_across_statements_and_read_back_whole()
 {
    let test_cases = [
        PublicationBytesTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            nodes: 8,
            sql_bytes: (64, 1024 * 1024),
            expected_whole_and_split: (true, true, true),
        },
        PublicationBytesTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            nodes: 8,
            sql_bytes: (64, 1024 * 1024),
            expected_whole_and_split: (true, true, true),
        },
    ];
    for test_case in test_cases {
        let (small, bulky) = run(async {
            (
                publication_statements(test_case.backend, (test_case.nodes, test_case.sql_bytes.0))
                    .await,
                publication_statements(test_case.backend, (test_case.nodes, test_case.sql_bytes.1))
                    .await,
            )
        });
        assert_eq!(
            (small.1, bulky.1, bulky.0 > small.0),
            test_case.expected_whole_and_split,
            "{}: {} statements for small bodies, {} for bulky ones",
            test_case.description,
            small.0,
            bulky.0
        );
    }
}

#[test]
fn given_a_group_of_10_or_100_member_jobs_when_a_person_requests_its_run_then_queuing_it_issues_the_same_statements()
 {
    let test_cases = [
        GroupQueueCostTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            members: (10, 100),
            expected_added_statements: 0,
        },
        GroupQueueCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            members: (10, 100),
            expected_added_statements: 0,
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        let (few, many) = run(async {
            (
                group_request_statements(test_case.backend, test_case.members.0).await,
                group_request_statements(test_case.backend, test_case.members.1).await,
            )
        });
        assert_eq!(
            many,
            few + test_case.expected_added_statements,
            "{}: queuing a group of {} members issues the statements one of {} does",
            test_case.description,
            test_case.members.1,
            test_case.members.0
        );
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
