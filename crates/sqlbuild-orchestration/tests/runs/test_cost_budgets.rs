//! Each scheduler step and heavy write on a job group issues the same store statements, decodes the same node definitions, and holds the writer lock briefly, at 50 nodes and at 5,000.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::runs::tests::cost_budget_helpers::{
    interrupted_unreadable_group, step_costs, unreadable_group_turn,
};
use crate::runs::tests::test_types::{
    CostBudgetTestCase, InterruptedUnreadableGroupTestCase, StepCost, UnreadableGroupCostTestCase,
};
use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;

/// The steps held to a budget. A step that grows with the group joins with the change that makes it flat.
const STEPS: &[&str] = &[
    "admit the group",
    "advance a group with a queued member retry",
    "cancel a queued member",
    "cancel the group",
    "request a group run",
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
fn given_an_unreadable_group_of_100_members_when_the_scheduler_stops_after_one_page_then_the_group_shows_it_is_ending_and_the_next_pass_ends_every_member_without_launching_one()
 {
    let test_cases = [
        InterruptedUnreadableGroupTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            members: 100,
            expected_more: true,
            expected_stopped: &[
                ("group running cancelling", 1),
                ("job cancelled", 10),
                ("job queued", 90),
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
                ("group running cancelling", 1),
                ("job cancelled", 10),
                ("job queued", 90),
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
            "{}: after one page the group is cancelling and its other members wait",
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
