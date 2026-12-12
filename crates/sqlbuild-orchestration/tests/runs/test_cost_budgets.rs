//! Each scheduler step and heavy write on a job group issues the same store statements, decodes the same node definitions, and holds the writer lock briefly, at 50 nodes and at 5,000.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::platform::constants::WORK_PROGRESS_INTERVAL;
use crate::runs::tests::cost_budget_helpers::{
    group_request_statements, publication_statements, step_costs,
};
use crate::runs::tests::test_types::{
    CostBudgetTestCase, GroupQueueCostTestCase, PublicationBytesTestCase, StepCost,
};
use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;

/// The steps held to a budget. A step that grows with the group joins with the change that makes it flat.
const STEPS: &[&str] = &[
    "admit the group",
    "advance a group with a queued member retry",
    "cancel a queued member",
    "cancel the group",
    "publish the group",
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
