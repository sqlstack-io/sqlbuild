//! Each scheduler step and heavy write on a job group issues the same store statements, decodes the same node definitions, and holds the writer lock briefly, at 50 nodes and at 5,000.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::runs::tests::cost_budget_helpers::{batch_turn_costs, step_costs};
use crate::runs::tests::test_types::{BatchTurnCostTestCase, CostBudgetTestCase, StepCost};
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

/// A writer turn of node changes reads the run, the events already stored and the nodes it touches once each, then writes the events, node rows, log lines and run once each; the per-change path issues about ten statements for each change.
const MOST_STATEMENTS_PER_TURN: usize = 16;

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
            expected_most_statements_per_turn: MOST_STATEMENTS_PER_TURN,
        },
        BatchTurnCostTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            batches: (50, 500),
            expected_stored: true,
            expected_new_on_retry: 0,
            expected_ordered: true,
            expected_most_statements_per_turn: MOST_STATEMENTS_PER_TURN,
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
        assert!(
            many.statements_per_turn <= test_case.expected_most_statements_per_turn,
            "{}: a writer turn applies its node changes in {} statements, not one or more per change",
            test_case.description,
            many.statements_per_turn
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
