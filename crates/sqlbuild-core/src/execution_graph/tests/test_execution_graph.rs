use crate::execution_graph::main::execution_graph::execution_graph;
use crate::execution_graph::main::record_outcome::record_outcome;
use crate::execution_graph::main::skip_reason::skip_reason;
use crate::execution_graph::main::verdict::verdict;
use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict};

fn graph(nodes: &[&str], edges: &[(&str, &str)]) -> ExecutionGraph {
    execution_graph(
        nodes.iter().map(|n| (*n).to_owned()),
        edges.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())),
    )
}

fn skip(root: &str, cause: SkipCause) -> Verdict {
    Verdict::Skip { root: root.to_owned(), cause }
}

#[test]
fn a_failed_asset_holds_back_the_loader_that_depends_on_it() {
    // An asset, the loader's source load whose `depends_on` names it, and a model reading the source.
    let g = graph(&["asset:a", "source:l", "model:m"], &[("asset:a", "source:l"), ("source:l", "model:m")]);
    let mut o = Outcomes::for_graph(&g);
    assert_eq!(verdict(&g, &o, "source:l"), Verdict::Run);
    o = record_outcome(&g, o, "asset:a", Outcome::Failed).0;
    assert_eq!(verdict(&g, &o, "source:l"), skip("asset:a", SkipCause::Failed));
    assert_eq!(verdict(&g, &o, "model:m"), skip("asset:a", SkipCause::Failed));
}

#[test]
fn a_succeeded_upstream_holds_nothing_back() {
    let g = graph(&["asset:a", "source:l"], &[("asset:a", "source:l")]);
    let (o, held) = record_outcome(&g, Outcomes::for_graph(&g), "asset:a", Outcome::Succeeded);
    assert!(held.is_empty());
    assert_eq!(verdict(&g, &o, "source:l"), Verdict::Run);
}

#[test]
fn a_node_held_back_on_the_way_keeps_the_first_failure_as_the_root() {
    // A fails; B was held back for it and reports skipped; L, past B, still blames A only.
    let g = graph(&["asset:a", "asset:b", "source:l"], &[("asset:a", "asset:b"), ("asset:b", "source:l")]);
    let mut o = Outcomes::for_graph(&g);
    o = record_outcome(&g, o, "asset:a", Outcome::Failed).0;
    o = record_outcome(&g, o, "asset:b", Outcome::Skipped).0;
    assert_eq!(verdict(&g, &o, "source:l"), skip("asset:a", SkipCause::Failed));
}

#[test]
fn the_first_root_holds_when_two_upstreams_fail() {
    let g = graph(&["x", "y", "z"], &[("x", "z"), ("y", "z")]);
    let mut o = Outcomes::for_graph(&g);
    o = record_outcome(&g, o, "y", Outcome::Failed).0;
    o = record_outcome(&g, o, "x", Outcome::Failed).0;
    assert_eq!(verdict(&g, &o, "z"), skip("y", SkipCause::Failed));
}

#[test]
fn an_upstream_not_run_holds_back_downstream_as_not_run() {
    let g = graph(&["asset:a", "source:l"], &[("asset:a", "source:l")]);
    let mut o = Outcomes::for_graph(&g);
    o = record_outcome(&g, o, "asset:a", Outcome::NotRun).0;
    assert_eq!(verdict(&g, &o, "source:l"), skip("asset:a", SkipCause::NotRun));
}

#[test]
fn edges_outside_the_build_and_repeats_are_left_out() {
    let g = graph(&["a", "b"], &[("a", "b"), ("a", "b"), ("gone", "b"), ("a", "a")]);
    assert_eq!(g.edge_count(), 1);
}

#[test]
fn skips_have_two_wordings() {
    assert_eq!(skip_reason("asset:a", SkipCause::Failed), "upstream asset:a failed");
    assert_eq!(skip_reason("asset:a", SkipCause::NotRun), "upstream asset:a was not run");
}

#[test]
fn holding_back_a_10k_node_build_visits_each_edge_at_most_once() {
    // A layered graph of 10,000 nodes, each reading two nodes of the layer above; every root of the
    // first layer fails in turn, which would revisit shared downstream nodes without the hold-once rule.
    let width: usize = 100;
    let layers: usize = 100;
    let name = |layer: usize, i: usize| format!("n{layer}_{i}");
    let nodes: Vec<String> = (0..layers).flat_map(|l| (0..width).map(move |i| name(l, i))).collect();
    let mut edges: Vec<(String, String)> = Vec::new();
    for l in 1..layers {
        for i in 0..width {
            edges.push((name(l - 1, i), name(l, i)));
            edges.push((name(l - 1, (i + 1) % width), name(l, i)));
        }
    }
    let g = execution_graph(nodes, edges);
    let mut o = Outcomes::for_graph(&g);
    let mut held: usize = 0;
    for i in 0..width {
        let (next, newly) = record_outcome(&g, o, &name(0, i), Outcome::Failed);
        o = next;
        held += newly.len();
    }
    assert_eq!(held, width * (layers - 1));
    assert!(o.visits <= g.edge_count() as u64, "{} visits for {} edges", o.visits, g.edge_count());
}
