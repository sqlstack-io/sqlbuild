use std::time::{Duration, Instant};

use crate::plan::main::core_plan::core_plan;
use crate::plan::main::finalize_waves::finalize_waves;
use crate::plan::main::propagate_invalidation::propagate_invalidation;
use crate::plan::models::{CorePlan, Cycle};
use crate::plan::tests::helpers::{PROJECT, graph};
use crate::plan::tests::test_types::{
    CorePlanTestCase, GraphTestCase, InvalidationScalingTestCase, InvalidationTestCase,
    OrderTestCase, WavesScalingTestCase, WavesTestCase,
};
use dagnet_discovery::graph::main::dependency_order::dependency_order;
use dagnet_discovery::graph::models::Graph;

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
            description: "C reading A through unselected B waits for A",
            upstream: &[&[], &[0], &[1]],
            selected: &[true, false, true],
            expected_waves: Ok(vec![vec![0], vec![2]]),
        },
        WavesTestCase {
            description: "a chain of unselected nodes passes the order through, and an unselected root orders nothing",
            upstream: &[&[], &[0], &[1], &[2, 4], &[]],
            selected: &[true, false, false, true, false],
            expected_waves: Ok(vec![vec![0], vec![3]]),
        },
        WavesTestCase {
            description: "an unselected node below every selected one orders nothing",
            upstream: &[&[], &[0], &[]],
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
            expected_invalidated: vec![1, 3, 4],
        },
        InvalidationTestCase {
            description: "a diamond is invalidated once on both branches",
            upstream: &[&[], &[0], &[0], &[1, 2]],
            changed: &[0],
            expected_invalidated: vec![0, 1, 2, 3],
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
fn given_upstream_rows_when_ordering_then_takes_the_smallest_ready_key_or_reports_the_cycle() {
    let test_cases = [
        OrderTestCase {
            description: "the smallest ready key goes first, not the first listed",
            upstream: &[("d", &["c", "a"]), ("c", &["b"]), ("a", &[])],
            expected_order: Ok(vec!["a", "b", "c", "d"]),
        },
        OrderTestCase {
            description: "a repeated upstream entry still orders its reader once, after it",
            upstream: &[("a", &["b", "b"]), ("b", &[])],
            expected_order: Ok(vec!["b", "a"]),
        },
        OrderTestCase {
            description: "a cycle leaves over its keys and their readers, ascending",
            upstream: &[("y", &["x"]), ("x", &["y"]), ("z", &["y"]), ("a", &[])],
            expected_order: Err(vec!["x", "y", "z"]),
        },
    ];
    for test_case in test_cases {
        let upstream: Vec<(&str, Vec<&str>)> = test_case
            .upstream
            .iter()
            .map(|(key, deps)| (*key, deps.to_vec()))
            .collect();

        assert_eq!(
            dependency_order(&upstream),
            test_case.expected_order,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_upstream_rows_when_planning_then_returns_the_order_and_each_nodes_readers() {
    let test_cases = [
        CorePlanTestCase {
            description: "readers follow row order then unkeyed dependencies, each list ascending",
            upstream: &[("d", &["c", "a", "a"]), ("b", &["c"]), ("a", &[])],
            expected_plan: Ok(CorePlan {
                order: vec!["a", "c", "b", "d"],
                downstream: vec![
                    ("d", vec![]),
                    ("b", vec![]),
                    ("a", vec!["d", "d"]),
                    ("c", vec!["b", "d"]),
                ],
            }),
        },
        CorePlanTestCase {
            description: "a cycle returns the keys it leaves unordered instead of a plan",
            upstream: &[("b", &["a"]), ("a", &["b"]), ("c", &[])],
            expected_plan: Err(vec!["a", "b"]),
        },
    ];
    for test_case in test_cases {
        let upstream: Vec<(&str, Vec<&str>)> = test_case
            .upstream
            .iter()
            .map(|(key, deps)| (*key, deps.to_vec()))
            .collect();

        assert_eq!(
            core_plan(&upstream),
            test_case.expected_plan,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_many_sources_each_read_once_when_invalidating_each_then_work_stays_linear() {
    let test_cases = [InvalidationScalingTestCase {
        description: "each source's walk visits only the source and its one reader",
        sources: 100_000,
        expected_max_duration: Duration::from_secs(2),
    }];
    for test_case in test_cases {
        let upstream: Vec<Vec<usize>> = (0..test_case.sources)
            .flat_map(|source| [Vec::new(), vec![source * 2]])
            .collect();
        let graph = Graph::from_upstream(upstream);
        let started = Instant::now();
        let reached: usize = (0..test_case.sources)
            .map(|source| propagate_invalidation(&graph, &[source * 2]).len())
            .sum();

        assert_eq!(reached, test_case.sources * 2, "{}", test_case.description);
        assert!(
            started.elapsed() < test_case.expected_max_duration,
            "{}: took {:?}",
            test_case.description,
            started.elapsed()
        );
    }
}

#[test]
fn given_a_wide_unselected_layer_between_selected_nodes_when_finalizing_waves_then_work_stays_linear_in_edges()
 {
    let test_cases = [WavesScalingTestCase {
        description: "readers behind a fully connected unselected layer wait for every root once",
        width: 600,
        expected_max_duration: Duration::from_secs(2),
    }];
    for test_case in test_cases {
        let width = test_case.width;
        let roots: Vec<usize> = (0..width).collect();
        let layer: Vec<usize> = (width..2 * width).collect();
        let upstream: Vec<Vec<usize>> = std::iter::repeat_n(Vec::new(), width)
            .chain(std::iter::repeat_n(roots.clone(), width))
            .chain(std::iter::repeat_n(layer.clone(), width))
            .collect();
        let selected: Vec<bool> = (0..3 * width).map(|node| node / width != 1).collect();
        let graph = Graph::from_upstream(upstream);
        let started = Instant::now();
        let waves = finalize_waves(&graph, &selected);

        assert_eq!(
            waves,
            Ok(vec![roots.clone(), (2 * width..3 * width).collect()]),
            "{}",
            test_case.description
        );
        assert!(
            started.elapsed() < test_case.expected_max_duration,
            "{}: took {:?}",
            test_case.description,
            started.elapsed()
        );
    }
}
