//! Each scheduler step and heavy write on a job group issues the same store statements, decodes the same node definitions, and holds the writer lock briefly, at 50 nodes and at 5,000.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::runs::tests::cost_budget_helpers::{member_turn_costs, step_costs};
use crate::runs::tests::test_types::{
    CostBudgetTestCase, MemberTurnCost, MemberTurnCostTestCase, StepCost,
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
fn given_a_group_of_10_or_100_members_when_a_cancel_or_a_failed_seed_ends_them_then_each_writer_turn_costs_the_same_and_one_pass_ends_every_member()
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
        let statements =
            |costs: &BTreeMap<&'static str, MemberTurnCost>| -> BTreeMap<&'static str, usize> {
                costs
                    .iter()
                    .map(|(step, cost)| (*step, cost.statements))
                    .collect()
            };
        assert_eq!(
            statements(&many),
            statements(&few),
            "{}: a writer turn issues the statements with 100 members it issues with 10",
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
