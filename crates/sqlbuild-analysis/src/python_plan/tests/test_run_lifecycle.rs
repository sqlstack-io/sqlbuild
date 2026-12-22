use std::collections::BTreeSet;

use crate::python_plan::main::run_lifecycle::run_lifecycle;
use crate::python_plan::models::{RoundTripLoader, RunLifecycle};
use crate::python_plan::tests::helpers::{edges, lifecycle_nodes, names};
use crate::python_plan::tests::test_types::LifecycleTestCase;

#[test]
fn given_selection_when_classifying_lifecycle_then_matches_python_regions() {
    let test_cases = [
        LifecycleTestCase {
            description: "a loader pulls its selected upstream assets into ingress",
            selected: &["fetch_rates", "load_orders", "report", "check_orders"],
            nodes: &[
                ("fetch_rates", "asset", &[]),
                ("load_orders", "loader", &[]),
                ("report", "asset", &[("model", "orders")]),
                ("check_orders", "check", &[]),
            ],
            upstream: &[("load_orders", &["fetch_rates", "unselected"])],
            load_deps: &[],
            expected_ingress: &["fetch_rates", "load_orders"],
            expected_loaders: &["load_orders"],
            expected_read_side: &["report"],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "a selected loader upstream of another loader is ingress",
            selected: &["sync_orders", "load_orders"],
            nodes: &[
                ("sync_orders", "loader", &[]),
                ("load_orders", "loader", &[]),
            ],
            upstream: &[("load_orders", &["sync_orders"])],
            load_deps: &[],
            expected_ingress: &["load_orders", "sync_orders"],
            expected_loaders: &["load_orders", "sync_orders"],
            expected_read_side: &[],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "a loader whose selected upstream reads SQL loads after it, gated by it",
            selected: &["score_orders", "package_scores", "partner_scores"],
            nodes: &[
                ("score_orders", "asset", &[("model", "orders")]),
                ("package_scores", "asset", &[]),
                ("partner_scores", "loader", &[]),
            ],
            upstream: &[
                ("partner_scores", &["package_scores"]),
                ("package_scores", &["score_orders"]),
            ],
            load_deps: &[],
            expected_ingress: &[],
            expected_loaders: &[],
            expected_read_side: &["package_scores", "score_orders"],
            expected_round_trips: &[(
                "partner_scores",
                &["package_scores", "score_orders"],
                &["package_scores"],
            )],
        },
        LifecycleTestCase {
            description: "only the assets a loader reads directly can let it run",
            selected: &[
                "fetch_rates",
                "score_orders",
                "package_scores",
                "partner_scores",
            ],
            nodes: &[
                ("fetch_rates", "asset", &[]),
                ("score_orders", "asset", &[("model", "orders")]),
                ("package_scores", "asset", &[]),
                ("partner_scores", "loader", &[]),
            ],
            upstream: &[
                ("partner_scores", &["package_scores", "fetch_rates"]),
                ("package_scores", &["score_orders"]),
            ],
            load_deps: &[],
            expected_ingress: &[],
            expected_loaders: &[],
            expected_read_side: &["fetch_rates", "package_scores", "score_orders"],
            expected_round_trips: &[(
                "partner_scores",
                &["fetch_rates", "package_scores", "score_orders"],
                &["fetch_rates", "package_scores"],
            )],
        },
        LifecycleTestCase {
            description: "a loader selected without its SQL-reading upstream is ordinary ingress",
            selected: &["partner_scores"],
            nodes: &[
                ("score_orders", "asset", &[("model", "orders")]),
                ("partner_scores", "loader", &[]),
            ],
            upstream: &[("partner_scores", &["score_orders"])],
            load_deps: &[],
            expected_ingress: &["partner_scores"],
            expected_loaders: &["partner_scores"],
            expected_read_side: &[],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "a selected asset a load depends on runs at ingress with its selected upstream",
            selected: &["fetch_rates", "export_orders", "report"],
            nodes: &[
                ("fetch_rates", "asset", &[]),
                ("export_orders", "asset", &[]),
                ("report", "asset", &[("model", "orders")]),
            ],
            upstream: &[("export_orders", &["fetch_rates"])],
            load_deps: &["export_orders", "unselected_export"],
            expected_ingress: &["export_orders", "fetch_rates"],
            expected_loaders: &[],
            expected_read_side: &["report"],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "an asset a load depends on that reads SQL runs after it, so the load lists its file once it has run",
            selected: &["export_orders", "report"],
            nodes: &[
                ("export_orders", "asset", &[("model", "prepare_orders")]),
                ("report", "asset", &[("model", "orders")]),
            ],
            upstream: &[],
            load_deps: &["export_orders"],
            expected_ingress: &[],
            expected_loaders: &[],
            expected_read_side: &["export_orders", "report"],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "an asset a load depends on whose selected upstream reads SQL runs after it, with that upstream",
            selected: &["export_orders", "publish_orders"],
            nodes: &[
                ("export_orders", "asset", &[("model", "prepare_orders")]),
                ("publish_orders", "asset", &[]),
            ],
            upstream: &[("publish_orders", &["export_orders"])],
            load_deps: &["publish_orders"],
            expected_ingress: &[],
            expected_loaders: &[],
            expected_read_side: &["export_orders", "publish_orders"],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "a load's dependency selected without its SQL-reading upstream is ordinary ingress",
            selected: &["publish_orders"],
            nodes: &[
                ("export_orders", "asset", &[("model", "prepare_orders")]),
                ("publish_orders", "asset", &[]),
            ],
            upstream: &[("publish_orders", &["export_orders"])],
            load_deps: &["publish_orders"],
            expected_ingress: &["publish_orders"],
            expected_loaders: &[],
            expected_read_side: &[],
            expected_round_trips: &[],
        },
        LifecycleTestCase {
            description: "a round-trip loader a load depends on stays in the SQL build, after the SQL it reads",
            selected: &["score_orders", "partner_scores"],
            nodes: &[
                ("score_orders", "asset", &[("model", "orders")]),
                ("partner_scores", "loader", &[]),
            ],
            upstream: &[("partner_scores", &["score_orders"])],
            load_deps: &["partner_scores"],
            expected_ingress: &[],
            expected_loaders: &[],
            expected_read_side: &["score_orders"],
            expected_round_trips: &[("partner_scores", &["score_orders"], &["score_orders"])],
        },
        LifecycleTestCase {
            description: "of a load's two dependencies, the one that reads SQL runs after it and the other at ingress",
            selected: &["export_orders", "fetch_rates"],
            nodes: &[
                ("export_orders", "asset", &[("model", "prepare_orders")]),
                ("fetch_rates", "asset", &[]),
            ],
            upstream: &[],
            load_deps: &["export_orders", "fetch_rates"],
            expected_ingress: &["fetch_rates"],
            expected_loaders: &[],
            expected_read_side: &["export_orders"],
            expected_round_trips: &[],
        },
    ];

    for test_case in test_cases {
        let selected: BTreeSet<String> = test_case
            .selected
            .iter()
            .map(|name| (*name).to_owned())
            .collect();

        let lifecycle: RunLifecycle = run_lifecycle(
            &selected,
            &lifecycle_nodes(test_case.nodes),
            (
                &edges(test_case.upstream),
                &test_case
                    .load_deps
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            ),
        );

        assert_eq!(
            lifecycle,
            RunLifecycle {
                ingress_names: names(test_case.expected_ingress),
                ingress_loader_names: names(test_case.expected_loaders),
                read_side_names: names(test_case.expected_read_side),
                round_trip_loaders: test_case
                    .expected_round_trips
                    .iter()
                    .map(|(name, gates, frontier)| RoundTripLoader {
                        name: (*name).to_owned(),
                        gates: names(gates),
                        frontier: names(frontier),
                    })
                    .collect(),
            },
            "{}",
            test_case.description
        );
    }
}
