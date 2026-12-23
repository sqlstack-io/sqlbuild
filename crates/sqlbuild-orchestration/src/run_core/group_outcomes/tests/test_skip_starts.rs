use std::collections::BTreeSet;
use std::convert::Infallible;

use dagnet_engine::execution_graph::main::execution_graph::execution_graph;
use dagnet_engine::execution_graph::main::record_outcome::record_outcome;
use dagnet_engine::execution_graph::models::{ExecutionGraph, Outcome, Outcomes};

use crate::run_core::group_outcomes::main::held_back::held_back;
use crate::run_core::group_outcomes::main::standing_seeds::standing_seeds;
use crate::run_core::group_outcomes::models::{
    HeldBackKind, SkipStart, SkipStarts, UpstreamNodeOutcome, UpstreamOutcome, UpstreamRoot,
};
use crate::run_core::group_outcomes::tests::test_types::SkipOriginTestCase;

#[test]
fn given_a_member_build_when_a_node_is_held_back_then_its_origin_names_the_member_it_traces_to() {
    let test_cases = [
        SkipOriginTestCase {
            description: "a reader of a node this member reran and failed names no other member, though another member's seed has the same root",
            edges: vec![
                ("model:orders", "model:recent"),
                ("model:recent", "model:daily"),
                ("model:orders", "model:totals"),
            ],
            seeds: vec![
                ("model:orders", UpstreamNodeOutcome::Failed),
                ("model:recent", UpstreamNodeOutcome::NotRun),
            ],
            selected: vec!["model:orders", "model:daily", "model:totals"],
            recorded: vec![("model:orders", Outcome::Failed)],
            node: "model:totals",
            expected_root: "model:orders",
            expected_job: None,
        },
        SkipOriginTestCase {
            description: "a reader of another member's unrun node names that member, though this one reran the root",
            edges: vec![
                ("model:orders", "model:recent"),
                ("model:recent", "model:daily"),
            ],
            seeds: vec![
                ("model:orders", UpstreamNodeOutcome::Failed),
                ("model:recent", UpstreamNodeOutcome::NotRun),
            ],
            selected: vec!["model:orders", "model:daily"],
            recorded: vec![("model:orders", Outcome::Succeeded)],
            node: "model:daily",
            expected_root: "model:orders",
            expected_job: Some("nightly"),
        },
    ];

    for test_case in test_cases {
        let mut nodes: Vec<String> = Vec::new();
        for (from, to) in &test_case.edges {
            nodes.extend([(*from).to_owned(), (*to).to_owned()]);
        }
        let edges: Vec<(String, String)> = test_case
            .edges
            .iter()
            .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
            .collect();
        let graph: ExecutionGraph =
            execution_graph(nodes, edges, (Vec::new(), Vec::new()), Vec::new());
        let upstream: Vec<UpstreamOutcome> = test_case
            .seeds
            .iter()
            .map(|(node, outcome)| UpstreamOutcome {
                node_key: (*node).to_owned(),
                outcome: *outcome,
                root: Some(UpstreamRoot {
                    node_key: "model:orders".to_owned(),
                    job_key: Some("nightly".to_owned()),
                    kind: HeldBackKind::Failure,
                }),
            })
            .collect();
        let selected: BTreeSet<String> = test_case
            .selected
            .iter()
            .map(|node| (*node).to_owned())
            .collect();
        let (seeds, mut starts): (Vec<UpstreamOutcome>, SkipStarts) =
            standing_seeds(&upstream, &selected, |_| Ok::<bool, Infallible>(true))
                .expect("every model's output stands");
        let (mut outcomes, held) = held_back(
            &graph,
            Outcomes::for_graph(&graph),
            &seeds,
            test_case.selected.iter().copied(),
        );
        starts.held(&held);
        for (node, outcome) in &test_case.recorded {
            outcomes = record_outcome(&graph, outcomes, node, *outcome).0;
        }
        let origin: SkipStart = starts
            .origin(&graph, &outcomes, test_case.node)
            .expect("the node is held back, so it has a skip origin");
        assert_eq!(
            (origin.root.as_str(), origin.job_key.as_deref()),
            (test_case.expected_root, test_case.expected_job),
            "{}",
            test_case.description
        );
    }
}
