use crate::execution_graph::_helpers::held_chain::held_chain;
use crate::execution_graph::main::because_of::because_of;
use crate::execution_graph::main::execution_graph::execution_graph;
use crate::execution_graph::main::record_outcome::record_outcome;
use crate::execution_graph::main::seed_outcomes::seed_outcomes;
use crate::execution_graph::main::skip_reason::skip_reason;
use crate::execution_graph::main::unended_upstream::unended_upstream;
use crate::execution_graph::main::verdict::verdict;
use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict};
use crate::execution_graph::tests::helpers::{any_of, graph, layered, skip};
use crate::execution_graph::tests::test_types::{
    BecauseOfTestCase, EdgeCountTestCase, JoinTestCase, SeedTestCase, UnendedTestCase,
    VerdictTestCase, WordingTestCase, WorkTestCase,
};

#[test]
fn given_recorded_outcomes_when_deciding_a_node_then_holds_it_back_for_the_first_root() {
    let chain = vec![
        ("asset:a", "asset:b"),
        ("asset:b", "source:l"),
        ("source:l", "model:m"),
    ];
    let test_cases = [
        VerdictTestCase {
            description: "a failed asset holds back the loader that depends on it and its readers",
            edges: chain.clone(),
            checks: vec![],
            gates: vec![],
            recorded: vec![("asset:a", Outcome::Failed)],
            node: "model:m",
            expected_verdict: skip("asset:a", SkipCause::Failed),
            expected_held: vec!["asset:b", "source:l", "model:m"],
        },
        VerdictTestCase {
            description: "a node held back on the way keeps the first failure as the root",
            edges: chain.clone(),
            checks: vec![],
            gates: vec![],
            recorded: vec![("asset:a", Outcome::Failed), ("asset:b", Outcome::NotRun)],
            node: "source:l",
            expected_verdict: skip("asset:a", SkipCause::Failed),
            expected_held: vec!["asset:b", "source:l", "model:m"],
        },
        VerdictTestCase {
            description: "an upstream that was not run holds downstream back as not run",
            edges: chain.clone(),
            checks: vec![],
            gates: vec![],
            recorded: vec![("asset:b", Outcome::NotRun)],
            node: "model:m",
            expected_verdict: skip("asset:b", SkipCause::NotRun),
            expected_held: vec!["source:l", "model:m"],
        },
        VerdictTestCase {
            description: "succeeded and kept upstreams hold nothing back",
            edges: chain.clone(),
            checks: vec![],
            gates: vec![],
            recorded: vec![("asset:a", Outcome::Succeeded), ("source:l", Outcome::Kept)],
            node: "model:m",
            expected_verdict: Verdict::Run,
            expected_held: vec![],
        },
        VerdictTestCase {
            description: "of two failed upstreams, the one recorded first is the root",
            edges: vec![("model:x", "model:z"), ("model:y", "model:z")],
            checks: vec![],
            gates: vec![],
            recorded: vec![("model:y", Outcome::Failed), ("model:x", Outcome::Failed)],
            node: "model:z",
            expected_verdict: skip("model:y", SkipCause::Failed),
            expected_held: vec!["model:z"],
        },
        VerdictTestCase {
            description: "a failed test holds back the nodes it checks and what reads them",
            edges: vec![
                ("model:m", "sql_test:t"),
                ("model:n", "sql_test:t"),
                ("model:m", "model:d"),
            ],
            checks: vec![("sql_test:t", "model:m"), ("sql_test:t", "model:n")],
            gates: vec![],
            recorded: vec![("sql_test:t", Outcome::Failed)],
            node: "model:d",
            expected_verdict: skip("sql_test:t", SkipCause::Failed),
            expected_held: vec!["model:m", "model:n", "model:d"],
        },
        VerdictTestCase {
            description: "a failure upstream of a test does not reach what the test checks",
            edges: vec![
                ("model:u", "model:n"),
                ("model:m", "sql_test:t"),
                ("model:n", "sql_test:t"),
            ],
            checks: vec![("sql_test:t", "model:m"), ("sql_test:t", "model:n")],
            gates: vec![],
            recorded: vec![("model:u", Outcome::Failed)],
            node: "model:m",
            expected_verdict: Verdict::Run,
            expected_held: vec!["model:n", "sql_test:t"],
        },
        VerdictTestCase {
            description: "a gated load is kept while no frontier gate succeeded",
            edges: vec![("asset:f", "source:l"), ("asset:g", "source:l")],
            checks: vec![],
            gates: vec![
                ("source:l", "asset:g", false),
                ("source:l", "asset:f", true),
            ],
            recorded: vec![("asset:g", Outcome::Kept)],
            node: "source:l",
            expected_verdict: Verdict::Keep {
                root: "asset:g".to_owned(),
            },
            expected_held: vec![],
        },
        VerdictTestCase {
            description: "a gated load runs once a frontier gate succeeded",
            edges: vec![("asset:f", "source:l"), ("asset:g", "source:l")],
            checks: vec![],
            gates: vec![
                ("source:l", "asset:g", false),
                ("source:l", "asset:f", true),
            ],
            recorded: vec![("asset:g", Outcome::Kept), ("asset:f", Outcome::Succeeded)],
            node: "source:l",
            expected_verdict: Verdict::Run,
            expected_held: vec![],
        },
        VerdictTestCase {
            description: "a failed gate holds a gated load back even when a frontier gate succeeded",
            edges: vec![("asset:f", "source:l"), ("asset:g", "source:l")],
            checks: vec![],
            gates: vec![
                ("source:l", "asset:g", false),
                ("source:l", "asset:f", true),
            ],
            recorded: vec![
                ("asset:f", Outcome::Succeeded),
                ("asset:g", Outcome::Failed),
            ],
            node: "source:l",
            expected_verdict: skip("asset:g", SkipCause::Failed),
            expected_held: vec!["source:l"],
        },
        VerdictTestCase {
            description: "a load failing after one of its tables loaded leaves that table's readers to run",
            edges: vec![
                ("load:shop", "source:orders"),
                ("load:shop", "source:customers"),
                ("source:orders", "model:order_names"),
                ("source:customers", "model:customer_names"),
            ],
            checks: vec![],
            gates: vec![],
            recorded: vec![
                ("source:orders", Outcome::Succeeded),
                ("load:shop", Outcome::Failed),
            ],
            node: "model:order_names",
            expected_verdict: Verdict::Run,
            expected_held: vec!["source:customers", "model:customer_names"],
        },
        VerdictTestCase {
            description: "a gated load without a frontier runs once every gate succeeded",
            edges: vec![("asset:g", "source:l")],
            checks: vec![],
            gates: vec![("source:l", "asset:g", false)],
            recorded: vec![("asset:g", Outcome::Succeeded)],
            node: "source:l",
            expected_verdict: Verdict::Run,
            expected_held: vec![],
        },
    ];

    for test_case in test_cases {
        let g: ExecutionGraph = graph(&test_case.edges, &test_case.checks, &test_case.gates);
        let mut outcomes: Outcomes = Outcomes::for_graph(&g);
        let mut held: Vec<String> = Vec::new();
        for (node, outcome) in &test_case.recorded {
            let (next, newly) = record_outcome(&g, outcomes, node, *outcome);
            outcomes = next;
            held.extend(newly);
        }
        let mut expected_held: Vec<String> = test_case
            .expected_held
            .iter()
            .map(|node| (*node).to_owned())
            .collect();
        held.sort();
        expected_held.sort();
        assert_eq!(
            verdict(&g, &outcomes, test_case.node),
            test_case.expected_verdict,
            "{}",
            test_case.description
        );
        assert_eq!(held, expected_held, "{}", test_case.description);
    }
}

#[test]
fn given_a_node_that_does_not_run_when_asking_why_then_names_the_upstream_it_read() {
    let chain = vec![
        ("asset:a", "asset:b"),
        ("asset:b", "source:l"),
        ("source:l", "model:m"),
    ];
    let test_cases = [
        BecauseOfTestCase {
            description: "a reader two nodes below a failure names its direct upstream, not the root",
            edges: chain.clone(),
            gates: vec![],
            recorded: vec![("asset:a", Outcome::Failed)],
            node: "model:m",
            expected_because_of: Some("source:l"),
        },
        BecauseOfTestCase {
            description: "a node directly below the root names the root",
            edges: chain.clone(),
            gates: vec![],
            recorded: vec![("asset:a", Outcome::Failed)],
            node: "asset:b",
            expected_because_of: Some("asset:a"),
        },
        BecauseOfTestCase {
            description: "a node kept by a gate that only kept its output names the gate",
            edges: vec![("asset:a", "asset:v")],
            gates: vec![("asset:v", "source:g", false)],
            recorded: vec![("asset:a", Outcome::Succeeded), ("source:g", Outcome::Kept)],
            node: "asset:v",
            expected_because_of: Some("source:g"),
        },
        BecauseOfTestCase {
            description: "a node that runs names nothing",
            edges: chain,
            gates: vec![],
            recorded: vec![("asset:a", Outcome::Succeeded)],
            node: "asset:b",
            expected_because_of: None,
        },
    ];

    for test_case in test_cases {
        let g: ExecutionGraph = graph(&test_case.edges, &[], &test_case.gates);
        let mut outcomes: Outcomes = Outcomes::for_graph(&g);
        for (node, outcome) in &test_case.recorded {
            outcomes = record_outcome(&g, outcomes, node, *outcome).0;
        }
        assert_eq!(
            because_of(&g, &outcomes, test_case.node).as_deref(),
            test_case.expected_because_of,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_node_joining_any_upstream_when_deciding_it_then_one_success_runs_it() {
    let test_cases = [
        JoinTestCase {
            description: "one upstream kept its output and one succeeded, so the node runs",
            recorded: vec![("asset:a", Outcome::Kept), ("asset:b", Outcome::Succeeded)],
            expected_verdict: Verdict::Run,
        },
        JoinTestCase {
            description: "every upstream only kept its output, so the node keeps its own",
            recorded: vec![("asset:b", Outcome::Kept), ("asset:a", Outcome::Kept)],
            expected_verdict: Verdict::Keep {
                root: "asset:a".to_owned(),
            },
        },
        JoinTestCase {
            description: "one upstream failed, so the node is skipped for it though the other succeeded",
            recorded: vec![
                ("asset:a", Outcome::Succeeded),
                ("asset:b", Outcome::Failed),
            ],
            expected_verdict: skip("asset:b", SkipCause::Failed),
        },
        JoinTestCase {
            description: "both upstreams failed, so the failure recorded first is the root",
            recorded: vec![("asset:b", Outcome::Failed), ("asset:a", Outcome::Failed)],
            expected_verdict: skip("asset:b", SkipCause::Failed),
        },
    ];

    for test_case in test_cases {
        let g: ExecutionGraph = any_of("asset:z", &["asset:a", "asset:b"]);
        let mut outcomes: Outcomes = Outcomes::for_graph(&g);
        for (node, outcome) in &test_case.recorded {
            outcomes = record_outcome(&g, outcomes, node, *outcome).0;
        }
        assert_eq!(
            verdict(&g, &outcomes, "asset:z"),
            test_case.expected_verdict,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_node_that_never_became_ready_when_asking_why_then_names_its_first_unended_upstream() {
    let test_cases = [
        UnendedTestCase {
            description: "one upstream ended and the other never did",
            recorded: vec![("asset:a", Outcome::Succeeded)],
            expected_upstream: Some("asset:b"),
        },
        UnendedTestCase {
            description: "every upstream ended",
            recorded: vec![("asset:a", Outcome::Succeeded), ("asset:b", Outcome::Kept)],
            expected_upstream: None,
        },
    ];

    for test_case in test_cases {
        let g: ExecutionGraph = any_of("asset:z", &["asset:a", "asset:b"]);
        let mut outcomes: Outcomes = Outcomes::for_graph(&g);
        for (node, outcome) in &test_case.recorded {
            outcomes = record_outcome(&g, outcomes, node, *outcome).0;
        }
        assert_eq!(
            unended_upstream(&g, &outcomes, "asset:z", |_| true).as_deref(),
            test_case.expected_upstream,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_edges_when_building_the_graph_then_counts_each_distinct_edge_once() {
    let test_cases = [EdgeCountTestCase {
        description: "repeats, self edges and edges to nodes outside the build are left out",
        nodes: vec!["a", "b"],
        edges: vec![("a", "b"), ("a", "b"), ("gone", "b"), ("a", "a")],
        expected_edge_count: 1,
    }];

    for test_case in test_cases {
        let edges = test_case
            .edges
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()));
        let nodes = test_case.nodes.iter().map(|node| (*node).to_owned());
        let g: ExecutionGraph = execution_graph(
            nodes,
            edges.collect::<Vec<_>>(),
            (Vec::new(), Vec::new()),
            Vec::new(),
        );
        assert_eq!(
            g.edge_count(),
            test_case.expected_edge_count,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_root_and_cause_when_wording_a_skip_then_uses_one_of_two_wordings() {
    let test_cases = [
        WordingTestCase {
            description: "a failed root, named without its kind",
            root: "asset:fetch_orders",
            cause: SkipCause::Failed,
            expected_reason: "upstream fetch_orders failed",
        },
        WordingTestCase {
            description: "a root that was not run",
            root: "raw_orders",
            cause: SkipCause::NotRun,
            expected_reason: "upstream raw_orders was not run",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            skip_reason(test_case.root, test_case.cause),
            test_case.expected_reason,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_10k_node_build_when_every_root_fails_then_visits_each_edge_at_most_once() {
    let test_cases = [WorkTestCase {
        description: "shared downstream nodes are held once, however many roots reach them",
        width: 100,
        layers: 100,
        expected_held: 100 * 99,
    }];

    for test_case in test_cases {
        let g: ExecutionGraph = layered(test_case.width, test_case.layers);
        let mut outcomes: Outcomes = Outcomes::for_graph(&g);
        let mut held: usize = 0;
        for i in 0..test_case.width {
            let (next, newly) = record_outcome(&g, outcomes, &format!("n0_{i}"), Outcome::Failed);
            outcomes = next;
            held += newly.len();
        }
        assert_eq!(held, test_case.expected_held, "{}", test_case.description);
        assert!(
            outcomes.visits <= g.edge_count() as u64,
            "{}: {} visits for {} edges",
            test_case.description,
            outcomes.visits,
            g.edge_count()
        );
    }
}

#[test]
fn given_outcomes_another_build_recorded_when_deciding_a_reader_then_decides_as_one_build_would() {
    let test_cases = [
        SeedTestCase {
            description: "a view another build did not run, for a load it skipped, holds back what reads it for that load",
            seeded: vec![(
                "model:chain_view",
                Outcome::NotRun,
                Some(("source:raw_chain", SkipCause::NotRun)),
            )],
            node: "model:chain_report",
            expected_verdict: skip("source:raw_chain", SkipCause::NotRun),
            expected_chain: vec![
                "source:raw_chain",
                "model:chain_view",
                "asset:rounds_chain",
                "model:chain_report",
            ],
        },
        SeedTestCase {
            description: "a view another build did not run, for a feed that failed there, holds back what reads it as failed",
            seeded: vec![(
                "model:chain_view",
                Outcome::NotRun,
                Some(("asset:feed_present", SkipCause::Failed)),
            )],
            node: "model:chain_report",
            expected_verdict: skip("asset:feed_present", SkipCause::Failed),
            expected_chain: vec![
                "asset:feed_present",
                "model:chain_view",
                "asset:rounds_chain",
                "model:chain_report",
            ],
        },
        SeedTestCase {
            description: "a view another build built stops a skip made upstream of it, as a relation that stands does",
            seeded: vec![
                ("asset:feed", Outcome::NotRun, None),
                ("asset:step", Outcome::Succeeded, None),
            ],
            node: "model:step_report",
            expected_verdict: Verdict::Run,
            expected_chain: vec![],
        },
        SeedTestCase {
            description: "a view another build built holds nothing back",
            seeded: vec![("model:chain_view", Outcome::Succeeded, None)],
            node: "model:chain_report",
            expected_verdict: Verdict::Run,
            expected_chain: vec![],
        },
        SeedTestCase {
            description: "a feed another build skipped softly keeps what reads only it, as one build keeps it",
            seeded: vec![("asset:feed", Outcome::Kept, None)],
            node: "asset:step",
            expected_verdict: Verdict::Keep {
                root: "asset:feed".to_owned(),
            },
            expected_chain: vec![],
        },
        SeedTestCase {
            description: "a failed node another build ran is its own root",
            seeded: vec![("model:chain_view", Outcome::Failed, None)],
            node: "asset:rounds_chain",
            expected_verdict: skip("model:chain_view", SkipCause::Failed),
            expected_chain: vec!["model:chain_view", "asset:rounds_chain"],
        },
    ];

    for test_case in test_cases {
        let g: ExecutionGraph = execution_graph(
            [
                "source:raw_chain",
                "asset:feed_present",
                "model:chain_view",
                "asset:rounds_chain",
                "model:chain_report",
                "asset:feed",
                "asset:step",
                "model:step_report",
            ]
            .map(str::to_owned),
            [
                ("model:chain_view", "asset:rounds_chain"),
                ("asset:rounds_chain", "model:chain_report"),
                ("asset:feed", "asset:step"),
                ("asset:step", "model:step_report"),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned())),
            (Vec::new(), Vec::new()),
            ["asset:step".to_owned()],
        );
        let outcomes: Outcomes = seed_outcomes(
            &g,
            Outcomes::for_graph(&g),
            test_case.seeded.iter().copied(),
        );
        assert_eq!(
            (
                verdict(&g, &outcomes, test_case.node),
                held_chain(&g, &outcomes, test_case.node)
            ),
            (
                test_case.expected_verdict,
                test_case
                    .expected_chain
                    .iter()
                    .map(|node| (*node).to_owned())
                    .collect::<Vec<String>>()
            ),
            "{}",
            test_case.description
        );
    }
}
