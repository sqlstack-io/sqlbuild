use crate::python_selection::tests::helpers::{
    discovered_python_graph, excluded_names, expected_names, expected_run, function_chain_run,
    indexed_folder, model_sink_run, node_names, published_orders_graph, run, run_over,
};
use crate::python_selection::tests::test_types::{
    InventoryTestCase, NodeSelectorTestCase, RunSelectionTestCase,
};

#[test]
fn given_python_node_selectors_when_resolving_then_names_match_python() {
    let test_cases = [
        NodeSelectorTestCase {
            description: "tag",
            select: &["tag:daily"],
            exclude: &[],
            expected_names: Ok(&["export_orders", "prepare_orders"]),
        },
        NodeSelectorTestCase {
            description: "typed selector with upstream",
            select: &["+asset:export_orders"],
            exclude: &[],
            expected_names: Ok(&["export_orders", "prepare_orders"]),
        },
        NodeSelectorTestCase {
            description: "explicit Python path",
            select: &["path:python/nodes/tasks"],
            exclude: &[],
            expected_names: Ok(&["prepare_orders"]),
        },
        NodeSelectorTestCase {
            description: "downstream minus checks",
            select: &["prepare_orders+"],
            exclude: &["check:*"],
            expected_names: Ok(&["export_orders", "load_events", "prepare_orders"]),
        },
        NodeSelectorTestCase {
            description: "intersection",
            select: &["asset:prepare_orders,tag:orders"],
            exclude: &[],
            expected_names: Ok(&["prepare_orders"]),
        },
        NodeSelectorTestCase {
            description: "path-between selector",
            select: &["a~b"],
            exclude: &[],
            expected_names: Err((
                "S011",
                "path-between selector 'a~b' is not supported for Python nodes yet",
            )),
        },
        NodeSelectorTestCase {
            description: "path without a root",
            select: &["path:other"],
            exclude: &[],
            expected_names: Err((
                "S012",
                "path selectors require an explicit root: use 'sql/models/' or 'python/nodes/'",
            )),
        },
        NodeSelectorTestCase {
            description: "unknown tag",
            select: &["tag:missing"],
            exclude: &[],
            expected_names: Err(("S008", "no Python nodes found with tag 'missing'")),
        },
        NodeSelectorTestCase {
            description: "SQL selector kind",
            select: &["seed:countries"],
            exclude: &[],
            expected_names: Err((
                "S010",
                "selector type 'seed' does not map to a Python node type",
            )),
        },
        NodeSelectorTestCase {
            description: "unknown name",
            select: &["missing"],
            exclude: &[],
            expected_names: Err(("S007", "unknown Python node selector 'missing'")),
        },
        NodeSelectorTestCase {
            description: "unit test",
            select: &["test:orders"],
            exclude: &[],
            expected_names: Err((
                "S013",
                "selector 'test:orders' selects a unit test; \
                 only `sqb test` and `sqb build` accept unit-test selectors",
            )),
        },
    ];

    for test_case in test_cases {
        let names = node_names(test_case.select, test_case.exclude);

        assert_eq!(
            names,
            expected_names(test_case.expected_names),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_run_selectors_when_resolving_then_selection_matches_python() {
    let test_cases = [
        RunSelectionTestCase {
            description: "everything without checks, intermediate loader as a source",
            select: &[],
            exclude: &[],
            expected_selection: Ok((
                &[
                    ("model", "orders"),
                    ("source", "load_events"),
                    ("source", "raw_customers"),
                    ("source", "raw_orders"),
                ],
                &[
                    "export_orders",
                    "load_events",
                    "prepare_orders",
                    "raw_orders",
                ],
            )),
        },
        RunSelectionTestCase {
            description: "upstream reaches declared SQL and its terminal loader",
            select: &["+export_orders"],
            exclude: &[],
            expected_selection: Ok((
                &[("model", "orders"), ("source", "raw_orders")],
                &["export_orders", "prepare_orders", "raw_orders"],
            )),
        },
        RunSelectionTestCase {
            description: "downstream reaches Python nodes declaring the SQL",
            select: &["orders+ prepare_orders"],
            exclude: &[],
            expected_selection: Ok((&[("model", "orders")], &["export_orders", "prepare_orders"])),
        },
        RunSelectionTestCase {
            description: "a check whose checked node is selected runs with it",
            select: &["tag:exports"],
            exclude: &[],
            expected_selection: Ok((&[], &["export_orders"])),
        },
        RunSelectionTestCase {
            description: "a check on a source a build does not load is refused even when selected",
            select: &["tag:customer_checks", "source:raw_customers"],
            exclude: &[],
            expected_selection: Err((
                "S000",
                "Python check 'check_raw_customers' checks source:raw_customers, which a build \
                 does not load, so the check would not run; run it with sqb check, or narrow the \
                 selector so it no longer matches the check.",
            )),
        },
        RunSelectionTestCase {
            description: "a check whose checked node is unselected names both",
            select: &["check:check_orders_export"],
            exclude: &[],
            expected_selection: Err((
                "S000",
                "Python check 'check_orders_export' checks asset:export_orders, which the \
                 selection does not include; select it too, or narrow the selector so it no \
                 longer matches the check.",
            )),
        },
        RunSelectionTestCase {
            description: "a node runs without its unselected Python upstream",
            select: &["load_events"],
            exclude: &[],
            expected_selection: Ok((&[("source", "load_events")], &["load_events"])),
        },
        RunSelectionTestCase {
            description: "managed source loader selected as a loader",
            select: &["loader:raw_orders"],
            exclude: &[],
            expected_selection: Err((
                "S007",
                "loader selector 'raw_orders' matches managed source loader 'raw_orders'; \
                 select it as source:raw_orders",
            )),
        },
        RunSelectionTestCase {
            description: "a managed source loader selected by kind selects the source it fills",
            select: &["kind:loader"],
            exclude: &[],
            expected_selection: Ok((
                &[("source", "load_events"), ("source", "raw_orders")],
                &["load_events", "raw_orders"],
            )),
        },
        RunSelectionTestCase {
            description: "excluding a managed source excludes its loader",
            select: &["kind:loader"],
            exclude: &["source:raw_orders"],
            expected_selection: Ok((&[("source", "load_events")], &["load_events"])),
        },
        RunSelectionTestCase {
            description: "kind selects every SQL resource of one kind",
            select: &["kind:model"],
            exclude: &[],
            expected_selection: Ok((&[("model", "orders")], &[])),
        },
        RunSelectionTestCase {
            description: "kind selects every Python node of one kind",
            select: &["kind:asset"],
            exclude: &[],
            expected_selection: Ok((&[], &["export_orders", "prepare_orders"])),
        },
        RunSelectionTestCase {
            description: "+ expands only the comma part it marks: upstream of a node, then only its sources",
            select: &["+export_orders,kind:source"],
            exclude: &[],
            // The source's loader comes with it: the two are one load.
            expected_selection: Ok((&[("source", "raw_orders")], &["raw_orders"])),
        },
        RunSelectionTestCase {
            description: "+ on a kind part expands that part before the intersection",
            select: &["kind:source,+orders"],
            exclude: &[],
            expected_selection: Ok((&[("source", "raw_orders")], &["raw_orders"])),
        },
        RunSelectionTestCase {
            description: "kind excludes like tag",
            select: &["tag:daily"],
            exclude: &["kind:asset"],
            expected_selection: Ok((&[("model", "orders")], &[])),
        },
        RunSelectionTestCase {
            description: "an unknown kind is refused",
            select: &["kind:modle"],
            exclude: &[],
            expected_selection: Err(("S007", "unknown node kind 'modle'")),
        },
        RunSelectionTestCase {
            description: "a kind the project has no nodes of is refused like an unknown tag",
            select: &["kind:udf"],
            exclude: &[],
            expected_selection: Err(("S000", "no nodes found of kind 'udf'")),
        },
        RunSelectionTestCase {
            description: "tag on neither side",
            select: &["tag:missing"],
            exclude: &[],
            expected_selection: Err((
                "S000",
                "no SQL resources or Python nodes found with tag 'missing'",
            )),
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            run(test_case.select, test_case.exclude),
            expected_run(test_case.expected_selection),
            "{}",
            test_case.description
        );
        assert_eq!(
            run_over(
                &published_orders_graph(),
                test_case.select,
                test_case.exclude
            ),
            expected_run(test_case.expected_selection),
            "{} (published snapshot nodes)",
            test_case.description
        );
    }
}

#[test]
fn given_relative_paths_when_indexing_then_folders_match_python_parent() {
    let test_cases = [
        InventoryTestCase {
            description: "nested file",
            relative_path: "python/nodes/tasks/orders.py",
            expected_folder: "python/nodes/tasks",
        },
        InventoryTestCase {
            description: "top-level file",
            relative_path: "orders.py",
            expected_folder: ".",
        },
        InventoryTestCase {
            description: "file at the filesystem root",
            relative_path: "/orders.py",
            expected_folder: "/",
        },
    ];

    for test_case in test_cases {
        let folder = indexed_folder(test_case.relative_path);

        assert_eq!(
            folder, test_case.expected_folder,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_check_exclude_tokens_when_resolving_then_unmatched_tokens_are_skipped() {
    let test_cases = [
        NodeSelectorTestCase {
            description: "unknown name, tag and path, and SQL kinds, are skipped",
            select: &[],
            exclude: &[
                "missing tag:missing path:python/nodes/none kind:udf",
                "tag:exports",
            ],
            expected_names: Ok(&["check_orders_export", "export_orders"]),
        },
        NodeSelectorTestCase {
            description: "other selector failures are raised",
            select: &[],
            exclude: &["path:other"],
            expected_names: Err((
                "S012",
                "path selectors require an explicit root: use 'sql/models/' or 'python/nodes/'",
            )),
        },
    ];

    for test_case in test_cases {
        let names = excluded_names(test_case.exclude);

        assert_eq!(
            names,
            expected_names(test_case.expected_names),
            "{} {:?}",
            test_case.description,
            test_case.select
        );
    }
}

#[test]
fn given_discovered_nodes_when_selecting_then_an_exact_name_is_one_node_and_the_asset_is_all() {
    let test_cases = [
        RunSelectionTestCase {
            description: "a bracketed name is that node, not a glob",
            select: &["step[a]"],
            exclude: &[],
            expected_selection: Ok((&[], &["step[a]"])),
        },
        RunSelectionTestCase {
            description: "a bracketed name with downstream",
            select: &["step[b]+"],
            exclude: &[],
            expected_selection: Ok((&[], &["step[b]", "step_total"])),
        },
        RunSelectionTestCase {
            description: "the asset selects every node of its family",
            select: &["asset:step"],
            exclude: &[],
            expected_selection: Ok((&[], &["step[a]", "step[b]"])),
        },
        RunSelectionTestCase {
            description: "the bare asset name selects the family too",
            select: &["step"],
            exclude: &["step[a]"],
            expected_selection: Ok((&[], &["step[b]"])),
        },
        RunSelectionTestCase {
            description: "a glob still matches across names",
            select: &["step*"],
            exclude: &[],
            expected_selection: Ok((&[], &["step[a]", "step[b]", "step_total"])),
        },
    ];
    let graph = discovered_python_graph();

    for test_case in test_cases {
        let selection = run_over(&graph, test_case.select, test_case.exclude);

        assert_eq!(
            selection,
            expected_run(test_case.expected_selection),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_excluded_function_when_resolving_a_run_then_only_it_is_left_out_and_the_functions_it_calls_stay()
 {
    let test_cases = [
        RunSelectionTestCase {
            description: "excluding one function keeps the function it calls, which another selected model calls",
            select: &["m n"],
            exclude: &["kind:udf,f"],
            expected_selection: Ok((&[("model", "m"), ("model", "n"), ("udf", "g")], &[])),
        },
        RunSelectionTestCase {
            description: "excluding every function leaves out each one",
            select: &["m n"],
            exclude: &["kind:udf"],
            expected_selection: Ok((&[("model", "m"), ("model", "n")], &[])),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            function_chain_run(test_case.select, test_case.exclude),
            expected_run(test_case.expected_selection),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_model_sinks_when_resolving_a_run_then_an_excluded_model_takes_its_sinks_with_it() {
    let test_cases = [
        RunSelectionTestCase {
            description: "a selected model brings its sinks",
            select: &["orders"],
            exclude: &[],
            expected_selection: Ok((
                &[
                    ("model", "orders"),
                    ("sink", "orders.crm"),
                    ("sink", "orders.serving"),
                ],
                &[],
            )),
        },
        RunSelectionTestCase {
            description: "an excluded model takes its sinks out of kind:sink",
            select: &["kind:sink customers"],
            exclude: &["orders"],
            expected_selection: Ok((&[("model", "customers")], &[])),
        },
        RunSelectionTestCase {
            description: "excluding one sink keeps the model and its other sink",
            select: &["orders"],
            exclude: &["sink:orders.serving"],
            expected_selection: Ok((&[("model", "orders"), ("sink", "orders.crm")], &[])),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            model_sink_run(test_case.select, test_case.exclude),
            expected_run(test_case.expected_selection),
            "{}",
            test_case.description
        );
    }
}
