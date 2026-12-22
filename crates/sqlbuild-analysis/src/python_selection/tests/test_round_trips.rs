use crate::python_selection::tests::helpers::{
    expected_round_trip, load_round_trip_error, round_trip_graph_error, round_trip_run,
};
use crate::python_selection::tests::test_types::{
    CycleTestCase, LoadRoundTripTestCase, RoundTripNodeSpec, RoundTripTestCase,
};

const DIRECT_CYCLE: &str = "loader 'partner_scores' is in a dependency cycle: loader 'partner_scores' -> \
                            asset 'score_orders' -> model 'scored_orders' -> source 'partner_scores' -> \
                            loader 'partner_scores'";
const SCORE_ORDERS: RoundTripNodeSpec = ("score_orders", "asset", &[], &[("model", "orders")]);
const PARTNER_SCORES: RoundTripNodeSpec = ("partner_scores", "loader", &["score_orders"], &[]);
const HELP: &str = "if this is intended, set `allow_warehouse_round_trips = true` under [settings] \
                    in sqlbuild_project.toml";
const CYCLE_HELP: &str = "each arrow points to what a node depends on; an asset upstream \
                          of a loader or load cannot read anything built from the source it fills";

#[test]
fn given_a_loader_depending_on_python_that_reads_sql_when_selecting_then_the_setting_decides() {
    let test_cases = [
        RoundTripTestCase {
            description: "a direct SQL-reading asset is refused by default",
            nodes: &[SCORE_ORDERS, PARTNER_SCORES],
            allow_warehouse_round_trips: false,
            select: &[],
            expected_selection: Err((
                "S000",
                "loader 'partner_scores' depends on asset 'score_orders', which reads SQL\n  \
                 This is a warehouse round trip: data leaves the warehouse and comes back through \
                 this loader.\n  Lineage and column lineage restart at the source \
                 'partner_scores', and builds and job\n  groups run the asset before the loader.",
                HELP,
            )),
        },
        RoundTripTestCase {
            description: "a transitive SQL-reading asset is refused by default and named with its path",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "orders")]),
                ("package_scores", "asset", &["score_orders"], &[]),
                ("partner_scores", "loader", &["package_scores"], &[]),
            ],
            allow_warehouse_round_trips: false,
            select: &[],
            expected_selection: Err((
                "S000",
                "loader 'partner_scores' depends on asset 'score_orders' (through asset \
                 'package_scores'), which reads SQL\n  This is a warehouse round trip: data \
                 leaves the warehouse and comes back through this loader.\n  Lineage and column \
                 lineage restart at the source 'partner_scores', and builds and job\n  groups run \
                 the asset before the loader.",
                HELP,
            )),
        },
        RoundTripTestCase {
            description: "the setting allows the round trip, which upstream selection follows",
            nodes: &[SCORE_ORDERS, PARTNER_SCORES],
            allow_warehouse_round_trips: true,
            select: &["+scored_orders"],
            expected_selection: Ok((
                &[
                    ("model", "orders"),
                    ("model", "scored_orders"),
                    ("source", "partner_scores"),
                ],
                &["partner_scores", "score_orders"],
            )),
        },
        RoundTripTestCase {
            description: "a loader depending on an asset that reads no SQL is always allowed",
            nodes: &[
                ("fetch_scores", "asset", &[], &[]),
                ("partner_scores", "loader", &["fetch_scores"], &[]),
            ],
            allow_warehouse_round_trips: false,
            select: &["+scored_orders"],
            expected_selection: Ok((
                &[
                    ("model", "orders"),
                    ("model", "scored_orders"),
                    ("source", "partner_scores"),
                ],
                &["fetch_scores", "partner_scores"],
            )),
        },
        RoundTripTestCase {
            description: "an asset reading what its downstream loader's source builds is a cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                PARTNER_SCORES,
            ],
            allow_warehouse_round_trips: true,
            select: &[],
            expected_selection: Err((
                "S000",
                "loader 'partner_scores' is in a dependency cycle: loader 'partner_scores' -> \
                 asset 'score_orders' -> model 'scored_orders' -> source 'partner_scores' -> \
                 loader 'partner_scores'",
                CYCLE_HELP,
            )),
        },
        RoundTripTestCase {
            description: "a cycle is reported before the setting is consulted",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                PARTNER_SCORES,
            ],
            allow_warehouse_round_trips: false,
            select: &[],
            expected_selection: Err((
                "S000",
                "loader 'partner_scores' is in a dependency cycle: loader 'partner_scores' -> \
                 asset 'score_orders' -> model 'scored_orders' -> source 'partner_scores' -> \
                 loader 'partner_scores'",
                CYCLE_HELP,
            )),
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            round_trip_run(
                test_case.nodes,
                test_case.allow_warehouse_round_trips,
                test_case.select
            ),
            expected_round_trip(test_case.expected_selection),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_whole_graph_boundaries_when_checked_without_a_selection_then_each_refusal_is_reported() {
    let test_cases = [
        CycleTestCase {
            description: "a loader's depends_on closes the cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("partner_scores", "loader", &["score_orders"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: Some(DIRECT_CYCLE),
        },
        CycleTestCase {
            description: "without the loader's depends_on there is no cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("partner_scores", "loader", &[], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: None,
        },
        CycleTestCase {
            description: "an asset's depends_on on another asset closes the cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("package_scores", "asset", &["score_orders"], &[]),
                ("partner_scores", "loader", &["package_scores"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: Some(
                "loader 'partner_scores' is in a dependency cycle: loader 'partner_scores' -> \
                 asset 'package_scores' -> asset 'score_orders' -> model 'scored_orders' -> \
                 source 'partner_scores' -> loader 'partner_scores'",
            ),
        },
        CycleTestCase {
            description: "an asset's depends_on closes the cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("scores_file", "asset", &["score_orders"], &[]),
                ("partner_scores", "loader", &["scores_file"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: Some(
                "loader 'partner_scores' is in a dependency cycle: loader 'partner_scores' -> \
                 asset 'scores_file' -> asset 'score_orders' -> model 'scored_orders' -> \
                 source 'partner_scores' -> loader 'partner_scores'",
            ),
        },
        CycleTestCase {
            description: "without the asset's depends_on there is no cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("package_scores", "asset", &[], &[]),
                ("partner_scores", "loader", &["package_scores"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: None,
        },
        CycleTestCase {
            description: "a Python node's dependency model, through a model ref to the source, closes the cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("partner_scores", "loader", &["score_orders"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: Some(DIRECT_CYCLE),
        },
        CycleTestCase {
            description: "a dependency model whose refs never reach the source closes no cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "orders")]),
                ("partner_scores", "loader", &["score_orders"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: true,
            expected_error: None,
        },
        CycleTestCase {
            description: "a loader downstream of an asset that reads SQL, without the setting, is a round trip",
            nodes: &[SCORE_ORDERS, PARTNER_SCORES],
            filled: true,
            allow_warehouse_round_trips: false,
            expected_error: Some(
                "loader 'partner_scores' depends on asset 'score_orders', which reads SQL\n  \
                 This is a warehouse round trip: data leaves the warehouse and comes back through \
                 this loader.\n  Lineage and column lineage restart at the source \
                 'partner_scores', and builds and job\n  groups run the asset before the loader.",
            ),
        },
        CycleTestCase {
            description: "an asset depending on the terminal loader instead of its source",
            nodes: &[
                ("fetch_scores", "asset", &[], &[]),
                ("partner_scores", "loader", &["fetch_scores"], &[]),
                ("report_scores", "asset", &["partner_scores"], &[]),
            ],
            filled: true,
            allow_warehouse_round_trips: false,
            expected_error: Some(
                "Python node 'report_scores' depends on terminal loader 'partner_scores'; \
                 depend on source 'partner_scores' instead",
            ),
        },
        CycleTestCase {
            description: "without the source's loader there is no cycle",
            nodes: &[
                ("score_orders", "asset", &[], &[("model", "scored_orders")]),
                ("partner_scores", "loader", &["score_orders"], &[]),
            ],
            filled: false,
            allow_warehouse_round_trips: true,
            expected_error: None,
        },
    ];
    for test_case in test_cases {
        let error = round_trip_graph_error(
            test_case.nodes,
            (test_case.filled, test_case.allow_warehouse_round_trips),
        );

        assert_eq!(
            error.as_deref(),
            test_case.expected_error,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_intermediate_loader_when_selecting_downstream_then_its_terminal_source_and_readers_build()
 {
    let test_cases = [
        RoundTripTestCase {
            description: "downstream reaches the source the terminal loader fills, and its readers",
            nodes: &[
                ("fetch_scores", "loader", &[], &[]),
                ("partner_scores", "loader", &["fetch_scores"], &[]),
            ],
            allow_warehouse_round_trips: false,
            select: &["fetch_scores+"],
            expected_selection: Ok((
                &[
                    ("model", "scored_orders"),
                    ("source", "fetch_scores"),
                    ("source", "partner_scores"),
                ],
                &["fetch_scores", "partner_scores"],
            )),
        },
        RoundTripTestCase {
            description: "an asset reading a model downstream of the filled source follows it",
            nodes: &[
                ("fetch_scores", "loader", &[], &[]),
                ("partner_scores", "loader", &["fetch_scores"], &[]),
                ("export_scores", "asset", &[], &[("model", "scored_orders")]),
            ],
            allow_warehouse_round_trips: false,
            select: &["fetch_scores+"],
            expected_selection: Ok((
                &[
                    ("model", "scored_orders"),
                    ("source", "fetch_scores"),
                    ("source", "partner_scores"),
                ],
                &["export_scores", "fetch_scores", "partner_scores"],
            )),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            round_trip_run(
                test_case.nodes,
                test_case.allow_warehouse_round_trips,
                test_case.select
            ),
            expected_round_trip(test_case.expected_selection),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_load_depending_on_python_that_reads_sql_when_checking_the_graph_then_the_setting_decides()
 {
    const EXPORT_ORDERS: RoundTripNodeSpec = (
        "export_orders",
        "asset",
        &[],
        &[("model", "prepare_orders")],
    );
    let test_cases = [
        LoadRoundTripTestCase {
            description: "a direct SQL-reading producer is refused by default",
            nodes: &[EXPORT_ORDERS],
            load_deps: &["export_orders"],
            allow_warehouse_round_trips: false,
            expected_error: Some(
                "load 'orders_file' depends on asset 'export_orders', which reads SQL; a SQLLoad \
                 load can't run that SQL upstream inline",
            ),
        },
        LoadRoundTripTestCase {
            description: "a transitive SQL-reading producer is refused by default and named with its path",
            nodes: &[
                EXPORT_ORDERS,
                ("publish_orders", "asset", &["export_orders"], &[]),
            ],
            load_deps: &["publish_orders"],
            allow_warehouse_round_trips: false,
            expected_error: Some(
                "load 'orders_file' depends on asset 'export_orders' (through asset \
                 'publish_orders'), which reads SQL; a SQLLoad load can't run that SQL upstream \
                 inline",
            ),
        },
        LoadRoundTripTestCase {
            description: "the setting allows a direct SQL-reading producer",
            nodes: &[EXPORT_ORDERS],
            load_deps: &["export_orders"],
            allow_warehouse_round_trips: true,
            expected_error: None,
        },
        LoadRoundTripTestCase {
            description: "the setting allows a transitive SQL-reading producer",
            nodes: &[
                EXPORT_ORDERS,
                ("publish_orders", "asset", &["export_orders"], &[]),
            ],
            load_deps: &["publish_orders"],
            allow_warehouse_round_trips: true,
            expected_error: None,
        },
        LoadRoundTripTestCase {
            description: "a producer reading SQL built from the load's own source closes a cycle the setting doesn't allow",
            nodes: &[("export_orders", "asset", &[], &[("model", "order_summary")])],
            load_deps: &["export_orders"],
            allow_warehouse_round_trips: true,
            expected_error: Some(
                "load 'orders_file' is in a dependency cycle: load 'orders_file' -> asset \
                 'export_orders' -> model 'order_summary' -> source 'orders_file' -> load \
                 'orders_file'",
            ),
        },
    ];

    for test_case in test_cases {
        let error: Option<String> = load_round_trip_error(
            test_case.nodes,
            (test_case.load_deps, test_case.allow_warehouse_round_trips),
        );

        assert_eq!(
            error.as_deref(),
            test_case.expected_error,
            "{}",
            test_case.description
        );
    }
}
