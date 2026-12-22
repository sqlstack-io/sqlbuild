use crate::assembly::project::types::ObjectKey;
use crate::graph::main::build_project_graph::build_project_graph;
use crate::graph::models::{GraphResource, ProjectGraph};
use crate::python_selection::main::published_python_graph::published_python_graph;
use crate::python_selection::main::python_node_graph_indexes::python_node_graph_indexes;
use crate::python_selection::main::python_sql_graph_error::python_sql_graph_error;
use crate::python_selection::main::resolve_python_node_excludes::resolve_python_node_excludes;
use crate::python_selection::main::resolve_python_node_selectors::resolve_python_node_selectors;
use crate::python_selection::main::resolve_python_sql_run_selection::resolve_python_sql_run_selection;
use crate::python_selection::models::{
    InventoryIndexes, InventoryNode, PublishedPythonNode, PythonSelectionGraph,
    PythonSelectionNode, RunSelection, SqlSelectionGraph,
};
use crate::python_selection::tests::test_types::{ExpectedRun, RoundTripNodeSpec, SelectorFailure};
use dagnet_selector_syntax::selector::errors::SelectorError;

type OwnedFailure = (String, String);
type OwnedRun = (Vec<ObjectKey>, Vec<String>);

/// `(name, kind, relative path, tags, upstream nodes, sql deps)`.
type NodeSpec = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

const ORDERS_NODES: &[NodeSpec] = &[
    (
        "load_events",
        "loader",
        "python/nodes/loaders/events.py",
        &[],
        &["prepare_orders"],
        &[],
    ),
    (
        "prepare_orders",
        "asset",
        "python/nodes/tasks/orders.py",
        &["orders", "daily"],
        &[],
        &[],
    ),
    (
        "export_orders",
        "asset",
        "python/nodes/assets/orders.py",
        &["exports", "daily"],
        &["prepare_orders"],
        &[("model", "orders")],
    ),
    (
        "check_orders_export",
        "check",
        "python/nodes/checks/orders.py",
        &["exports"],
        &["export_orders"],
        &[],
    ),
    (
        "raw_orders",
        "loader",
        "python/nodes/loaders/orders.py",
        &[],
        &[],
        &[],
    ),
    (
        "check_raw_customers",
        "check",
        "python/nodes/checks/customers.py",
        &["customer_checks"],
        &[],
        &[("source", "raw_customers")],
    ),
];

pub(super) fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

pub(super) fn key(pair: &(&str, &str)) -> ObjectKey {
    (pair.0.to_owned(), pair.1.to_owned())
}

fn failure(error: SelectorError) -> OwnedFailure {
    (error.code.to_owned(), error.message)
}

/// The orders nodes plus `step`, a `for_each` asset with items `a` and `b`, and `step_total`.
const DISCOVERED_NODES: &[NodeSpec] = &[
    (
        "step[a]",
        "asset",
        "python/nodes/plan/node.py",
        &[],
        &[],
        &[],
    ),
    (
        "step[b]",
        "asset",
        "python/nodes/plan/node.py",
        &[],
        &["step[a]"],
        &[],
    ),
    (
        "step_total",
        "asset",
        "python/nodes/plan/total.py",
        &[],
        &["step[b]"],
        &[],
    ),
];

/// The inventory rows of `nodes`.
fn inventory_nodes(nodes: &[NodeSpec]) -> Vec<InventoryNode> {
    nodes
        .iter()
        .map(|(name, _, path, tags, upstream, _)| InventoryNode {
            name: (*name).to_owned(),
            tags: owned(tags),
            relative_path: (*path).to_owned(),
            upstream: owned(upstream),
        })
        .collect()
}

/// The orders Python node graph, indexed by the native inventory.
pub(super) fn orders_python_graph() -> PythonSelectionGraph {
    python_graph(ORDERS_NODES)
}

/// The orders Python node graph with the discovered nodes of `step` and a node after them.
pub(super) fn discovered_python_graph() -> PythonSelectionGraph {
    python_graph(&[ORDERS_NODES, DISCOVERED_NODES].concat())
}

/// The Python node graph of `nodes`, indexed by the native inventory.
fn python_graph(nodes: &[NodeSpec]) -> PythonSelectionGraph {
    let indexes: InventoryIndexes = python_node_graph_indexes(&inventory_nodes(nodes));
    PythonSelectionGraph {
        nodes: nodes
            .iter()
            .map(|(name, kind, _, _, _, sql_deps)| PythonSelectionNode {
                name: (*name).to_owned(),
                kind: (*kind).to_owned(),
                sql_deps: sql_deps.iter().map(key).collect(),
            })
            .collect(),
        upstream: indexes.upstream,
        downstream: indexes.downstream,
        tags: indexes.tags,
        paths: indexes.paths,
    }
}

fn orders_sql_graph() -> ProjectGraph {
    let raw_orders: ObjectKey = key(&("source", "raw_orders"));
    build_project_graph(&[
        GraphResource {
            key: key(&("model", "orders")),
            deps: vec![raw_orders.clone()],
            tags: owned(&["daily"]),
            folder: Some(String::new()),
        },
        GraphResource {
            key: raw_orders,
            deps: Vec::new(),
            tags: Vec::new(),
            folder: None,
        },
        GraphResource {
            key: key(&("source", "raw_customers")),
            deps: Vec::new(),
            tags: Vec::new(),
            folder: None,
        },
    ])
}

/// The orders Python node graph as the server rebuilds it from published snapshot nodes.
pub(super) fn published_orders_graph() -> PythonSelectionGraph {
    let nodes: Vec<PublishedPythonNode> = ORDERS_NODES
        .iter()
        .map(
            |(name, kind, path, tags, upstream, sql_deps)| PublishedPythonNode {
                name: (*name).to_owned(),
                kind: (*kind).to_owned(),
                tags: owned(tags),
                folder: path
                    .rsplit_once('/')
                    .map_or(".", |(folder, _)| folder)
                    .to_owned(),
                deps: upstream
                    .iter()
                    .map(|upstream| {
                        let kind: &str = ORDERS_NODES
                            .iter()
                            .find(|node| node.0 == *upstream)
                            .map_or("asset", |node| node.1);
                        key(&(kind, upstream))
                    })
                    .chain(sql_deps.iter().map(key))
                    .collect(),
            },
        )
        .collect();
    published_python_graph(&nodes)
}

/// The Python node names the selectors resolve to over the orders graph.
pub(super) fn node_names(select: &[&str], exclude: &[&str]) -> Result<Vec<String>, OwnedFailure> {
    resolve_python_node_selectors(&orders_python_graph(), &owned(select), &owned(exclude))
        .map_err(failure)
}

/// The run selection over the orders SQL and Python graphs.
pub(super) fn run(select: &[&str], exclude: &[&str]) -> Result<OwnedRun, OwnedFailure> {
    run_over(&orders_python_graph(), select, exclude)
}

/// The run selection over the orders SQL graph and the given Python graph.
pub(super) fn run_over(
    python: &PythonSelectionGraph,
    select: &[&str],
    exclude: &[&str],
) -> Result<OwnedRun, OwnedFailure> {
    let graph: ProjectGraph = orders_sql_graph();
    let sources: Vec<(String, Option<String>)> =
        vec![("raw_orders".to_owned(), Some("raw_orders".to_owned()))];
    resolve_python_sql_run_selection(
        SqlSelectionGraph {
            graph: &graph,
            loads: &[],
            sources: &sources,
            allow_warehouse_round_trips: false,
        },
        python,
        &owned(select),
        &owned(exclude),
    )
    .map(
        |RunSelection {
             sql_keys,
             python_node_names,
         }| (sql_keys, python_node_names),
    )
    .map_err(failure)
}

/// An owned copy of an expected node-name result.
pub(super) fn expected_names(
    expected: Result<&[&str], SelectorFailure>,
) -> Result<Vec<String>, OwnedFailure> {
    expected
        .map(owned)
        .map_err(|(code, message)| (code.to_owned(), message.to_owned()))
}

/// An owned copy of an expected run result.
pub(super) fn expected_run(
    expected: Result<ExpectedRun, SelectorFailure>,
) -> Result<OwnedRun, OwnedFailure> {
    expected
        .map(|(keys, names)| (keys.iter().map(key).collect(), owned(names)))
        .map_err(|(code, message)| (code.to_owned(), message.to_owned()))
}

/// The folder the inventory indexes for one relative path.
pub(super) fn indexed_folder(relative_path: &str) -> String {
    let nodes: Vec<InventoryNode> = vec![InventoryNode {
        name: "node".to_owned(),
        tags: Vec::new(),
        relative_path: relative_path.to_owned(),
        upstream: Vec::new(),
    }];
    python_node_graph_indexes(&nodes)
        .paths
        .into_iter()
        .map(|(_, folder)| folder)
        .collect()
}

/// The Python node names `sqb check` exclude tokens name over the orders graph.
pub(super) fn excluded_names(exclude: &[&str]) -> Result<Vec<String>, OwnedFailure> {
    resolve_python_node_excludes(&orders_python_graph(), &owned(exclude)).map_err(failure)
}

/// The orders round-trip SQL graph: `scored_orders` reads `orders` and the `partner_scores` source.
fn round_trip_sql_graph() -> ProjectGraph {
    build_project_graph(&[
        GraphResource {
            key: key(&("model", "orders")),
            deps: Vec::new(),
            tags: Vec::new(),
            folder: Some(String::new()),
        },
        GraphResource {
            key: key(&("source", "partner_scores")),
            deps: Vec::new(),
            tags: Vec::new(),
            folder: None,
        },
        GraphResource {
            key: key(&("model", "scored_orders")),
            deps: vec![
                key(&("model", "orders")),
                key(&("source", "partner_scores")),
            ],
            tags: Vec::new(),
            folder: Some(String::new()),
        },
    ])
}

/// A Python graph of `(name, kind, upstream, SQL reads)` nodes.
fn round_trip_python_graph(nodes: &[RoundTripNodeSpec]) -> PythonSelectionGraph {
    let inventory: Vec<InventoryNode> = nodes
        .iter()
        .map(|(name, _, upstream, _)| InventoryNode {
            name: (*name).to_owned(),
            tags: Vec::new(),
            relative_path: "python/nodes/nodes.py".to_owned(),
            upstream: owned(upstream),
        })
        .collect();
    let indexes: InventoryIndexes = python_node_graph_indexes(&inventory);
    PythonSelectionGraph {
        nodes: nodes
            .iter()
            .map(|(name, kind, _, sql_deps)| PythonSelectionNode {
                name: (*name).to_owned(),
                kind: (*kind).to_owned(),
                sql_deps: sql_deps.iter().map(key).collect(),
            })
            .collect(),
        upstream: indexes.upstream,
        downstream: indexes.downstream,
        tags: indexes.tags,
        paths: indexes.paths,
    }
}

/// The run selection of a round-trip project, or the selector error's `(code, message, help)`.
pub(super) fn round_trip_run(
    nodes: &[RoundTripNodeSpec],
    allow_warehouse_round_trips: bool,
    select: &[&str],
) -> Result<OwnedRun, (String, String, String)> {
    let graph: ProjectGraph = round_trip_sql_graph();
    let sources: Vec<(String, Option<String>)> = vec![(
        "partner_scores".to_owned(),
        Some("partner_scores".to_owned()),
    )];
    resolve_python_sql_run_selection(
        SqlSelectionGraph {
            graph: &graph,
            loads: &[],
            sources: &sources,
            allow_warehouse_round_trips,
        },
        &round_trip_python_graph(nodes),
        &owned(select),
        &[],
    )
    .map(
        |RunSelection {
             sql_keys,
             python_node_names,
         }| (sql_keys, python_node_names),
    )
    .map_err(|error| {
        (
            error.code.to_owned(),
            error.message,
            error.help.unwrap_or_default(),
        )
    })
}

/// A round-trip case's expected selection, or its expected `(code, message, help)`, owned.
pub(super) fn expected_round_trip(
    expected: Result<ExpectedRun, (&str, &str, &str)>,
) -> Result<OwnedRun, (String, String, String)> {
    expected
        .map(|(keys, names)| (keys.iter().map(key).collect(), owned(names)))
        .map_err(|(code, message, help)| (code.to_owned(), message.to_owned(), help.to_owned()))
}

/// The whole-graph error of a round-trip project, when it has one; the loader fills its source only when `filled`.
pub(super) fn round_trip_graph_error(
    nodes: &[RoundTripNodeSpec],
    (filled, allow_warehouse_round_trips): (bool, bool),
) -> Option<String> {
    let graph: ProjectGraph = round_trip_sql_graph();
    let sources: Vec<(String, Option<String>)> = vec![(
        "partner_scores".to_owned(),
        filled.then(|| "partner_scores".to_owned()),
    )];
    python_sql_graph_error(
        SqlSelectionGraph {
            graph: &graph,
            loads: &[],
            sources: &sources,
            allow_warehouse_round_trips,
        },
        &round_trip_python_graph(nodes),
    )
    .map(|error| error.message)
}

/// The whole-graph error of a project whose load `orders_file`, depending on the Python nodes `load_deps`, fills the source `order_summary` reads.
pub(super) fn load_round_trip_error(
    nodes: &[RoundTripNodeSpec],
    (load_deps, allow_warehouse_round_trips): (&[&str], bool),
) -> Option<String> {
    let graph: ProjectGraph = build_project_graph(&[
        resource(("model", "prepare_orders"), &[], &[], Some("")),
        resource(("load", "orders_file"), &[], &[], None),
        resource(
            ("source", "orders_file"),
            &[("load", "orders_file")],
            &[],
            None,
        ),
        resource(
            ("model", "order_summary"),
            &[("source", "orders_file")],
            &[],
            Some(""),
        ),
    ]);
    let loads: Vec<(String, Vec<String>)> = vec![("orders_file".to_owned(), owned(load_deps))];
    python_sql_graph_error(
        SqlSelectionGraph {
            graph: &graph,
            loads: &loads,
            sources: &[("orders_file".to_owned(), None)],
            allow_warehouse_round_trips,
        },
        &round_trip_python_graph(nodes),
    )
    .map(|error| error.message)
}

pub(super) fn resource(
    (kind, name): (&str, &str),
    deps: &[(&str, &str)],
    tags: &[&str],
    folder: Option<&str>,
) -> GraphResource {
    GraphResource {
        key: key(&(kind, name)),
        deps: deps.iter().map(key).collect(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        folder: folder.map(str::to_owned),
    }
}

/// Orders and customers marts over a seed, a managed and an unmanaged source, and a shared function.
pub(super) fn overlap_shop_graph() -> ProjectGraph {
    build_project_graph(&[
        resource(("seed", "regions"), &[], &[], None),
        resource(("source", "raw_orders"), &[], &[], None),
        resource(("source", "raw_customers"), &[], &[], None),
        resource(("udf", "normalize_email"), &[], &[], None),
        resource(
            ("model", "stg_orders"),
            &[("source", "raw_orders")],
            &["orders"],
            Some("staging"),
        ),
        resource(
            ("model", "orders"),
            &[
                ("model", "stg_orders"),
                ("seed", "regions"),
                ("source", "raw_customers"),
                ("udf", "normalize_email"),
            ],
            &["orders"],
            Some("marts"),
        ),
        resource(
            ("model", "customers"),
            &[
                ("source", "raw_customers"),
                ("seed", "regions"),
                ("udf", "normalize_email"),
            ],
            &["customers"],
            Some("marts"),
        ),
        resource(
            ("model", "revenue"),
            &[("model", "orders")],
            &["finance", "orders"],
            Some("marts"),
        ),
    ])
}

/// The loader that fills `raw_orders`.
pub(super) fn overlap_python_graph() -> PythonSelectionGraph {
    PythonSelectionGraph {
        nodes: vec![PythonSelectionNode {
            name: "raw_orders".to_owned(),
            kind: "loader".to_owned(),
            sql_deps: Vec::new(),
        }],
        upstream: vec![("raw_orders".to_owned(), Vec::new())],
        downstream: vec![("raw_orders".to_owned(), Vec::new())],
        tags: Vec::new(),
        paths: vec![("raw_orders".to_owned(), "python/nodes/loaders".to_owned())],
    }
}

/// The run selection over model m calling udf f, which calls udf g, and model n calling g.
pub(super) fn function_chain_run(
    select: &[&str],
    exclude: &[&str],
) -> Result<OwnedRun, OwnedFailure> {
    let graph: ProjectGraph = build_project_graph(&[
        resource(("udf", "g"), &[], &[], None),
        resource(("udf", "f"), &[("udf", "g")], &[], None),
        resource(("model", "m"), &[("udf", "f")], &[], Some("")),
        resource(("model", "n"), &[("udf", "g")], &[], Some("")),
    ]);
    run_on(&graph, select, exclude)
}

/// The run selection over model orders with sinks serving and crm, and model customers.
pub(super) fn model_sink_run(select: &[&str], exclude: &[&str]) -> Result<OwnedRun, OwnedFailure> {
    let graph: ProjectGraph = build_project_graph(&[
        resource(("model", "orders"), &[], &[], Some("")),
        resource(
            ("sink", "orders.serving"),
            &[("model", "orders")],
            &[],
            None,
        ),
        resource(("sink", "orders.crm"), &[("model", "orders")], &[], None),
        resource(("model", "customers"), &[], &[], Some("")),
    ]);
    run_on(&graph, select, exclude)
}

/// The run selection over `graph` with no Python nodes, loads or sources.
fn run_on(
    graph: &ProjectGraph,
    select: &[&str],
    exclude: &[&str],
) -> Result<OwnedRun, OwnedFailure> {
    resolve_python_sql_run_selection(
        SqlSelectionGraph {
            graph,
            loads: &[],
            sources: &[],
            allow_warehouse_round_trips: false,
        },
        &python_graph(&[]),
        &owned(select),
        &owned(exclude),
    )
    .map(
        |RunSelection {
             sql_keys,
             python_node_names,
         }| (sql_keys, python_node_names),
    )
    .map_err(failure)
}
