use crate::execution_graph::main::execution_graph::execution_graph;
use crate::execution_graph::main::record_outcome::record_outcome;
use crate::execution_graph::main::skip_reason::skip_reason;
use crate::execution_graph::main::verdict::verdict;
use crate::execution_graph::models::{ExecutionGraph, Outcome, Outcomes, SkipCause, Verdict};

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

fn graph(nodes: &[&str], edges: &[(&str, &str)]) -> ExecutionGraph {
    gated_graph(nodes, edges, &[], &[])
}

fn gated_graph(
    nodes: &[&str],
    edges: &[(&str, &str)],
    checks: &[(&str, &str)],
    gates: &[(&str, &str, bool)],
) -> ExecutionGraph {
    execution_graph(
        nodes.iter().map(|n| (*n).to_owned()),
        pairs(edges),
        pairs(checks),
        gates
            .iter()
            .map(|(n, g, f)| ((*n).to_owned(), (*g).to_owned(), *f)),
    )
}

fn skip(root: &str, cause: SkipCause) -> Verdict {
    Verdict::Skip {
        root: root.to_owned(),
        cause,
    }
}

#[test]
fn a_failed_asset_holds_back_the_loader_that_depends_on_it() {
    // An asset, the loader's source load whose `depends_on` names it, and a model reading the source.
    let g = graph(
        &["asset:a", "source:l", "model:m"],
        &[("asset:a", "source:l"), ("source:l", "model:m")],
    );
    let mut o = Outcomes::for_graph(&g);
    assert_eq!(verdict(&g, &o, "source:l"), Verdict::Run);
    o = record_outcome(&g, o, "asset:a", Outcome::Failed).0;
    assert_eq!(
        verdict(&g, &o, "source:l"),
        skip("asset:a", SkipCause::Failed)
    );
    assert_eq!(
        verdict(&g, &o, "model:m"),
        skip("asset:a", SkipCause::Failed)
    );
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
    let g = graph(
        &["asset:a", "asset:b", "source:l"],
        &[("asset:a", "asset:b"), ("asset:b", "source:l")],
    );
    let mut o = Outcomes::for_graph(&g);
    o = record_outcome(&g, o, "asset:a", Outcome::Failed).0;
    o = record_outcome(&g, o, "asset:b", Outcome::NotRun).0;
    assert_eq!(
        verdict(&g, &o, "source:l"),
        skip("asset:a", SkipCause::Failed)
    );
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
    assert_eq!(
        verdict(&g, &o, "source:l"),
        skip("asset:a", SkipCause::NotRun)
    );
}

#[test]
fn edges_outside_the_build_and_repeats_are_left_out() {
    let g = graph(
        &["a", "b"],
        &[("a", "b"), ("a", "b"), ("gone", "b"), ("a", "a")],
    );
    assert_eq!(g.edge_count(), 1);
}

#[test]
fn skips_have_two_wordings() {
    assert_eq!(skip_reason("a", SkipCause::Failed), "upstream a failed");
    assert_eq!(
        skip_reason("raw_orders", SkipCause::NotRun),
        "upstream raw_orders was not run"
    );
}

#[test]
fn holding_back_a_10k_node_build_visits_each_edge_at_most_once() {
    // A layered graph of 10,000 nodes, each reading two nodes of the layer above; every root of the
    // first layer fails in turn, which would revisit shared downstream nodes without the hold-once rule.
    let width: usize = 100;
    let layers: usize = 100;
    let name = |layer: usize, i: usize| format!("n{layer}_{i}");
    let nodes: Vec<String> = (0..layers)
        .flat_map(|l| (0..width).map(move |i| name(l, i)))
        .collect();
    let mut edges: Vec<(String, String)> = Vec::new();
    for l in 1..layers {
        for i in 0..width {
            edges.push((name(l - 1, i), name(l, i)));
            edges.push((name(l - 1, (i + 1) % width), name(l, i)));
        }
    }
    let g = execution_graph(nodes, edges, Vec::new(), Vec::new());
    let mut o = Outcomes::for_graph(&g);
    let mut held: usize = 0;
    for i in 0..width {
        let (next, newly) = record_outcome(&g, o, &name(0, i), Outcome::Failed);
        o = next;
        held += newly.len();
    }
    assert_eq!(held, width * (layers - 1));
    assert!(
        o.visits <= g.edge_count() as u64,
        "{} visits for {} edges",
        o.visits,
        g.edge_count()
    );
}

#[test]
fn a_failed_test_holds_back_the_nodes_it_checks_and_what_reads_them() {
    // The test checks m and n; m feeds d. A failure upstream of the test must not reach n through it.
    let edges = [
        ("model:m", "sql_test:t"),
        ("model:n", "sql_test:t"),
        ("model:m", "model:d"),
        ("model:u", "model:n"),
    ];
    let checks = [("sql_test:t", "model:m"), ("sql_test:t", "model:n")];
    let g = gated_graph(
        &["model:u", "model:m", "model:n", "sql_test:t", "model:d"],
        &edges,
        &checks,
        &[],
    );
    let o = record_outcome(&g, Outcomes::for_graph(&g), "model:u", Outcome::Failed).0;
    assert_eq!(verdict(&g, &o, "model:m"), Verdict::Run);
    let o = record_outcome(&g, Outcomes::for_graph(&g), "sql_test:t", Outcome::Failed).0;
    assert_eq!(
        verdict(&g, &o, "model:d"),
        skip("sql_test:t", SkipCause::Failed)
    );
    assert_eq!(
        verdict(&g, &o, "model:n"),
        skip("sql_test:t", SkipCause::Failed)
    );
    assert_eq!(verdict(&g, &o, "sql_test:t"), Verdict::Run);
}

#[test]
fn a_kept_node_holds_nothing_back() {
    let g = graph(&["source:l", "model:m"], &[("source:l", "model:m")]);
    let (o, held) = record_outcome(&g, Outcomes::for_graph(&g), "source:l", Outcome::Kept);
    assert!(held.is_empty());
    assert_eq!(verdict(&g, &o, "model:m"), Verdict::Run);
}

#[test]
fn a_gated_load_runs_once_a_frontier_gate_succeeds_and_is_kept_otherwise() {
    let edges = [("asset:f", "source:l"), ("asset:g", "source:l")];
    let gates = [
        ("source:l", "asset:g", false),
        ("source:l", "asset:f", true),
    ];
    let g = gated_graph(&["asset:f", "asset:g", "source:l"], &edges, &[], &gates);
    let o = Outcomes::for_graph(&g);
    assert_eq!(
        verdict(&g, &o, "source:l"),
        Verdict::Keep {
            root: "asset:g".to_owned()
        }
    );
    let o = record_outcome(&g, o, "asset:g", Outcome::Kept).0;
    assert_eq!(
        verdict(&g, &o, "source:l"),
        Verdict::Keep {
            root: "asset:g".to_owned()
        }
    );
    let o = record_outcome(&g, o, "asset:f", Outcome::Succeeded).0;
    assert_eq!(verdict(&g, &o, "source:l"), Verdict::Run);
    let o = record_outcome(&g, o, "asset:g", Outcome::Failed).0;
    assert_eq!(
        verdict(&g, &o, "source:l"),
        skip("asset:g", SkipCause::Failed)
    );
}

#[test]
fn a_gated_load_runs_when_every_gate_succeeded_without_a_frontier() {
    let gates = [("source:l", "asset:g", false)];
    let g = gated_graph(
        &["asset:g", "source:l"],
        &[("asset:g", "source:l")],
        &[],
        &gates,
    );
    let o = record_outcome(&g, Outcomes::for_graph(&g), "asset:g", Outcome::Succeeded).0;
    assert_eq!(verdict(&g, &o, "source:l"), Verdict::Run);
}
