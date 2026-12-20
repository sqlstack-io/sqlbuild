use std::collections::BTreeMap;

use crate::graph::main::run_selector_ids::run_selector_ids;
use crate::graph::main::selection_named_sinks::selection_named_sinks;
use crate::graph::models::{ProjectGraph, RunResults};
use crate::graph::tests::helpers::{
    SINKS_PROJECT, failure, key, names, project_graph, run_selection,
};
use crate::graph::tests::test_types::{
    NamedSinksTestCase, RunSelectorErrorTestCase, RunSelectorIdsTestCase, RunSelectorTestCase,
};

#[test]
fn given_a_past_run_and_audits_when_resolving_then_run_and_audit_selectors_compose() {
    let test_cases = [
        RunSelectorTestCase {
            description: "failed: selects the run's failed nodes and failed audits, and the functions they need",
            select: &["failed:01a1d3b9"],
            exclude: &[],
            expected_keys: &["audit:orders_match_payments", "model:orders", "udf:tax"],
        },
        RunSelectorTestCase {
            description: "failed:+ adds what reads the failed nodes; an audit has nothing downstream",
            select: &["failed:01a1d3b9+"],
            exclude: &[],
            expected_keys: &[
                "audit:orders_match_payments",
                "model:customer_orders",
                "model:order_items",
                "model:orders",
                "udf:tax",
            ],
        },
        RunSelectorTestCase {
            description: "run: selects what the run selected that the project still has",
            select: &["run:01a1d3b9"],
            exclude: &[],
            expected_keys: &[
                "model:customers",
                "model:order_items",
                "model:orders",
                "udf:tax",
            ],
        },
        RunSelectorTestCase {
            description: "skipped: selects what the run skipped, without a function only an unselected model calls",
            select: &["skipped:01a1d3b9"],
            exclude: &[],
            expected_keys: &["model:order_items"],
        },
        RunSelectorTestCase {
            description: "an intersection keeps the failed nodes with the tag; audits have no tags",
            select: &["failed:01a1d3b9+,tag:finance"],
            exclude: &[],
            expected_keys: &["model:order_items"],
        },
        RunSelectorTestCase {
            description: "an exclusion drops the run's audits",
            select: &["failed:01a1d3b9"],
            exclude: &["audit:*"],
            expected_keys: &["model:orders", "udf:tax"],
        },
        RunSelectorTestCase {
            description: "a run selector joins other selectors",
            select: &["customers failed:01a1d3b9"],
            exclude: &[],
            expected_keys: &[
                "audit:orders_match_payments",
                "model:customers",
                "model:orders",
                "udf:tax",
            ],
        },
        RunSelectorTestCase {
            description: "audit: selects an audit by name or pattern",
            select: &["audit:not_null_*"],
            exclude: &[],
            expected_keys: &["audit:not_null_orders_id"],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            run_selection(true, test_case.select, test_case.exclude),
            Ok(names(test_case.expected_keys)),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_run_and_audit_selectors_when_unresolvable_then_fails_with_message() {
    let test_cases = [
        RunSelectorErrorTestCase {
            description: "an unknown audit suggests the closest",
            attached: true,
            select: &["audit:orders_match_payment"],
            expected_error: (
                "S007",
                "unknown audit name 'orders_match_payment'",
                Some("did you mean 'orders_match_payments'?"),
            ),
        },
        RunSelectorErrorTestCase {
            description: "a command that selects no audits refuses audit:",
            attached: false,
            select: &["audit:orders_match_payments"],
            expected_error: (
                "S010",
                "selector 'audit:orders_match_payments' selects an audit; only plan, build, test, audit, seed and load select audits",
                None,
            ),
        },
        RunSelectorErrorTestCase {
            description: "a command that reads no past runs refuses failed:",
            attached: false,
            select: &["failed:01a1d3b9+"],
            expected_error: (
                "S010",
                "selector 'failed:01a1d3b9' selects from a past run; only plan, check and the commands that run nodes read past runs",
                None,
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            run_selection(test_case.attached, test_case.select, &[]),
            Err(failure(test_case.expected_error)),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_selectors_when_scanning_then_run_ids_are_listed_as_typed() {
    let test_cases = [
        RunSelectorIdsTestCase {
            description: "each run kind names its run, inside intersections and with expansion",
            selectors: &[
                "failed:01a1d3b9+ customers,run:01a1d3c0",
                "skipped:01a1d3b9",
            ],
            expected_ids: &["01a1d3b9", "01a1d3c0"],
        },
        RunSelectorIdsTestCase {
            description: "other selectors name no run",
            selectors: &["job:nightly audit:not_null_orders_id tag:daily"],
            expected_ids: &[],
        },
    ];
    for test_case in test_cases {
        let selectors: Vec<String> = test_case
            .selectors
            .iter()
            .map(|selector| (*selector).to_owned())
            .collect();
        assert_eq!(
            run_selector_ids(&selectors),
            names(test_case.expected_ids),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_past_run_when_reading_its_named_sinks_then_only_its_failed_sinks_count() {
    let mut graph: ProjectGraph = project_graph(SINKS_PROJECT);
    let keys = |pairs: &[(&str, &str)]| pairs.iter().map(key).collect();
    graph.runs = Some(BTreeMap::from([(
        "01a1d3b9".to_owned(),
        RunResults {
            selected: keys(&[
                ("model", "orders"),
                ("sink", "orders.serving"),
                ("sink", "orders.archive"),
            ]),
            failed: keys(&[("model", "orders"), ("sink", "orders.serving")]),
            skipped: keys(&[("sink", "orders.archive")]),
        },
    )]));
    let test_cases = [
        NamedSinksTestCase {
            description: "failed: names the sinks the run refused or failed to deliver",
            select: &["failed:01a1d3b9"],
            expected_sinks: &["orders.serving"],
        },
        NamedSinksTestCase {
            description: "skipped: reaches the sinks the run skipped through their models",
            select: &["skipped:01a1d3b9"],
            expected_sinks: &[],
        },
        NamedSinksTestCase {
            description: "run: reaches the run's sinks through their models",
            select: &["run:01a1d3b9"],
            expected_sinks: &[],
        },
        NamedSinksTestCase {
            description: "sink: beside a run names that sink too",
            select: &["run:01a1d3b9 sink:orders.archive"],
            expected_sinks: &["orders.archive"],
        },
    ];

    for test_case in test_cases {
        let select: Vec<String> = test_case.select.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(
            selection_named_sinks(&graph, &select)
                .into_iter()
                .map(|(_, name)| name)
                .collect::<Vec<String>>(),
            test_case.expected_sinks,
            "{}",
            test_case.description
        );
    }
}
