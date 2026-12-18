use crate::plan::main::core_plan::core_plan;
use crate::plan::main::finalize_waves::finalize_waves;
use crate::plan::main::propagate_invalidation::propagate_invalidation;
use crate::plan::models::{CorePlan, Cycle};
use crate::plan::tests::helpers::{PROJECT, graph};
use crate::plan::tests::test_types::{
    CorePlanTestCase, GraphTestCase, InvalidationTestCase, WavesTestCase,
};

#[test]
fn given_upstream_rows_when_building_a_graph_then_keeps_distinct_inner_edges_both_ways() {
    let test_cases = [
        GraphTestCase {
            description: "repeats and edges outside the graph are dropped",
            upstream: &[&[], &[0, 0, 9], &[1, 0]],
            expected_upstream: vec![vec![], vec![0], vec![0, 1]],
            expected_downstream: vec![vec![1, 2], vec![2], vec![]],
        },
        GraphTestCase {
            description: "a node reading itself keeps the edge both ways",
            upstream: &[&[0]],
            expected_upstream: vec![vec![0]],
            expected_downstream: vec![vec![0]],
        },
    ];
    for test_case in test_cases {
        let built = graph(test_case.upstream);

        assert_eq!(
            (built.upstream, built.downstream),
            (test_case.expected_upstream, test_case.expected_downstream),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_selected_nodes_when_finalizing_waves_then_returns_sorted_dependency_waves() {
    let test_cases = [
        WavesTestCase {
            description: "ready nodes run together, each wave ascending",
            upstream: PROJECT,
            selected: &[true; 6],
            expected_waves: Ok(vec![vec![0, 3, 5], vec![1, 2], vec![4]]),
        },
        WavesTestCase {
            description: "a consumer waits for every producer",
            upstream: &[&[2], &[], &[1], &[0, 1]],
            selected: &[true; 4],
            expected_waves: Ok(vec![vec![1], vec![2], vec![0], vec![3]]),
        },
        WavesTestCase {
            description: "as SQLBuild's build scheduler does, C reading A through unselected B does not wait for A",
            upstream: &[&[], &[0], &[1]],
            selected: &[true, false, true],
            expected_waves: Ok(vec![vec![0, 2]]),
        },
        WavesTestCase {
            description: "a cycle leaves over its nodes and every node downstream of it",
            upstream: &[&[1], &[0], &[], &[1], &[3]],
            selected: &[true; 5],
            expected_waves: Err(Cycle {
                unscheduled: vec![0, 1, 3, 4],
            }),
        },
    ];
    for test_case in test_cases {
        let waves = finalize_waves(&graph(test_case.upstream), test_case.selected);

        assert_eq!(waves, test_case.expected_waves, "{}", test_case.description);
    }
}

#[test]
fn given_changed_nodes_when_propagating_then_invalidates_them_and_everything_downstream() {
    let test_cases = [
        InvalidationTestCase {
            description: "a root invalidates its chain and a node reading two branches",
            upstream: PROJECT,
            changed: &[3, 9],
            expected_invalidated: vec![false, true, false, true, true, false],
        },
        InvalidationTestCase {
            description: "a diamond is invalidated once on both branches",
            upstream: &[&[], &[0], &[0], &[1, 2]],
            changed: &[0],
            expected_invalidated: vec![true; 4],
        },
    ];
    for test_case in test_cases {
        let invalidated = propagate_invalidation(&graph(test_case.upstream), test_case.changed);

        assert_eq!(
            invalidated, test_case.expected_invalidated,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_selection_and_changes_when_planning_then_invalidates_through_unselected_nodes() {
    let test_cases = [CorePlanTestCase {
        description: "a change two hops up reaches a selected node",
        upstream: &[&[], &[0], &[1], &[]],
        selected: &[false, false, true, true],
        changed: &[0],
        expected_plan: Ok(CorePlan {
            invalidated: vec![true, true, true, false],
            waves: vec![vec![2, 3]],
        }),
    }];
    for test_case in test_cases {
        let plan = core_plan(
            &graph(test_case.upstream),
            test_case.selected,
            test_case.changed,
        );

        assert_eq!(plan, test_case.expected_plan, "{}", test_case.description);
    }
}
