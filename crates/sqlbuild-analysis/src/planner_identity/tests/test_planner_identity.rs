use std::collections::{HashMap, HashSet};

use crate::planner_identity::main::classify_selection_staleness::classify_selection_staleness;
use crate::planner_identity::main::function_fingerprint_sql::function_fingerprint_sql;
use crate::planner_identity::main::missing_upstream_message::missing_upstream_message;
use crate::planner_identity::main::missing_upstreams::missing_upstreams;
use crate::planner_identity::main::stale_upstream_warning_message::stale_upstream_warning_message;
use crate::planner_identity::main::topological_order::topological_order;
use crate::planner_identity::models::{
    AvailableUpstreams, FunctionFingerprintFields, MissingUpstream, MissingUpstreamFixes,
    StaleWarning, StalenessNames,
};
use crate::planner_identity::tests::helpers::{
    chain_staleness_graph, key, model, names, staleness_graph, texts,
};
use crate::planner_identity::tests::test_types::{
    BuildabilityTestCase, DeepChainTestCase, FunctionSqlTestCase, HashTestCase, OrderTestCase,
    StalenessTestCase, WarningTextTestCase,
};
use sqlbuild_core::fingerprint_identity::main::model_local_identity_hash::model_local_identity_hash;
use sqlbuild_core::fingerprint_identity::main::stable_identity_hash::stable_identity_hash;

#[test]
fn given_persisted_identity_inputs_when_hashing_then_matches_pinned_python_hashes() {
    let test_cases = [
        HashTestCase {
            description: "empty text",
            actual: stable_identity_hash(""),
            expected_hash: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        },
        HashTestCase {
            description: "unicode and carriage returns",
            actual: stable_identity_hash("orders\r\ncafé ☃"),
            expected_hash: "ba7e194792c57a2f2e3aa77441f680ac5823e5a19cbbef0113bd20d701aa4ab2",
        },
        HashTestCase {
            description: "model local identity",
            actual: model_local_identity_hash("q1", r#"{"config":{}}"#),
            expected_hash: "3f16f63bb7e4c297529a7814cdce6737d9fcc1f3ad695905c58daa2438613c16",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            test_case.actual, test_case.expected_hash,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_deep_chain_when_classifying_staleness_then_does_not_overflow_the_stack() {
    let test_cases = [DeepChainTestCase {
        description: "one hundred thousand chained models",
        depth: 100_000,
        expected_trigger_count: 99_999,
    }];
    for test_case in test_cases {
        let warnings: Vec<StaleWarning> =
            classify_selection_staleness(&chain_staleness_graph(test_case.depth));
        assert_eq!(
            warnings
                .iter()
                .map(|warning| warning.trigger_names.len())
                .sum::<usize>(),
            test_case.expected_trigger_count,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_function_fields_when_rendering_then_writes_one_field_per_line() {
    let test_cases = [
        FunctionSqlTestCase {
            description: "python function with packages and an unnamed argument",
            fields: FunctionFingerprintFields {
                language: "python".to_owned(),
                arguments: vec![
                    ("x".to_owned(), "int".to_owned()),
                    (String::new(), "text".to_owned()),
                ],
                returns: "table".to_owned(),
                return_columns: vec![("total".to_owned(), "double".to_owned())],
                runtime_version: "3.12".to_owned(),
                entry_point: String::new(),
                packages: texts(&["numpy", "pandas"]),
                dataframe: None,
                body_sql: "return x\r\n".to_owned(),
            },
            expected_sql: "language=python\narguments=x:int,:text\nreturns=table\nreturn_columns=total:double\n\
                 runtime_version=3.12\nentry_point=\npackages=numpy,pandas\nbody=\nreturn x\r\n",
        },
        FunctionSqlTestCase {
            description: "a python table function's frame library changes its definition",
            fields: FunctionFingerprintFields {
                language: "python".to_owned(),
                arguments: vec![("x".to_owned(), "int".to_owned())],
                returns: "TABLE".to_owned(),
                return_columns: vec![("total".to_owned(), "double".to_owned())],
                runtime_version: "3.12".to_owned(),
                entry_point: "main".to_owned(),
                packages: Vec::new(),
                dataframe: Some("pandas".to_owned()),
                body_sql: "return x".to_owned(),
            },
            expected_sql: "language=python\narguments=x:int\nreturns=TABLE\nreturn_columns=total:double\n\
                 runtime_version=3.12\nentry_point=main\npackages=\ndataframe=pandas\nbody=\nreturn x",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            function_fingerprint_sql(&test_case.fields),
            test_case.expected_sql,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_selection_when_classifying_staleness_then_names_changed_upstreams_outside_run() {
    let mut changed_outside = staleness_graph(
        &[
            (model("report"), &[model("orders"), key("seed", "regions")]),
            (model("orders"), &[model("raw_orders")]),
        ],
        &["report"],
    );
    changed_outside.changed = StalenessNames {
        models: names(&["raw_orders"]),
        seeds: names(&["regions"]),
        sources: HashSet::new(),
    };
    let mut run_parent = staleness_graph(
        &[
            (model("report"), &[model("orders")]),
            (model("orders"), &[model("raw_orders")]),
        ],
        &["report"],
    );
    run_parent.run.models = names(&["raw_orders", "report"]);
    run_parent.changed.models = names(&["raw_orders"]);
    let mut source_in_run = staleness_graph(
        &[(model("report"), &[key("source", "events")])],
        &["report"],
    );
    source_in_run.changed.sources = names(&["events"]);
    source_in_run.run.sources = names(&["events"]);
    let test_cases = [
        StalenessTestCase {
            description: "changed model and seed outside the run set",
            graph: changed_outside,
            expected_warnings: vec![StaleWarning {
                model_name: "report".to_owned(),
                trigger_names: texts(&["orders", "raw_orders", "regions"]),
            }],
        },
        StalenessTestCase {
            description: "changed parent runs but the middle model does not",
            graph: run_parent,
            expected_warnings: vec![StaleWarning {
                model_name: "report".to_owned(),
                trigger_names: texts(&["orders"]),
            }],
        },
        StalenessTestCase {
            description: "changed source in the run set",
            graph: source_in_run,
            expected_warnings: Vec::new(),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            classify_selection_staleness(&test_case.graph),
            test_case.expected_warnings,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_trigger_names_when_formatting_then_caps_the_list() {
    let test_cases = [
        WarningTextTestCase {
            description: "one trigger",
            trigger_names: texts(&["orders"]),
            expected_message: "selected model 'report' will build on 1 stale upstream(s) not selected for rebuild:\n    - orders\n    rebuild the closure to refresh them: --select +report",
        },
        WarningTextTestCase {
            description: "more than the display limit",
            trigger_names: texts(&["a", "b", "c", "d", "e", "f", "g"]),
            expected_message: "selected model 'report' will build on 7 stale upstream(s) not selected for rebuild:\n    - a\n    - b\n    - c\n    - d\n    - e\n    +2 more\n    rebuild the closure to refresh them: --select +report",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            stale_upstream_warning_message(
                ("selected model", "report"),
                "upstream(s)",
                &test_case.trigger_names
            ),
            test_case.expected_message,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_upstream_edges_when_ordering_then_orders_stably_or_reports_cycles() {
    let test_cases = [
        OrderTestCase {
            description: "smallest ready key first",
            upstream: vec![
                (model("report"), vec![model("orders"), key("seed", "regions")]),
                (model("orders"), vec![key("source", "raw")]),
            ],
            origins: HashMap::new(),
            expected_order: Ok(vec![
                key("seed", "regions"),
                key("source", "raw"),
                model("orders"),
                model("report"),
            ]),
        },
        OrderTestCase {
            description: "cycle through an injected edge",
            upstream: vec![
                (model("a"), vec![key("sql_test", "t")]),
                (key("sql_test", "t"), vec![model("a")]),
                (model("z"), vec![]),
            ],
            origins: HashMap::from([(
                (model("a"), key("sql_test", "t")),
                "SQL test 't' runs before 'a'".to_owned(),
            )]),
            expected_order: Err("Dependency cycle detected involving: model:a, sql_test:t (via SQL test 't' runs before 'a')".to_owned()),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            topological_order(&test_case.upstream, &test_case.origins),
            test_case.expected_order,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_selected_keys_when_checking_buildability_then_reports_missing_upstreams() {
    let test_cases = [
        BuildabilityTestCase {
            description: "lineage upstream missing for two dependents",
            selected: vec![model("b"), model("a")],
            upstream: HashMap::from([
                (model("a"), vec![model("raw"), key("source", "events")]),
                (model("b"), vec![model("raw"), model("built"), model("a")]),
            ]),
            available: AvailableUpstreams {
                existing_relations: names(&["built"]),
                ..AvailableUpstreams::default()
            },
            origins: HashMap::new(),
            fixes: MissingUpstreamFixes::default(),
            expected_missing: vec![MissingUpstream {
                key: model("raw"),
                required_by: vec![model("a"), model("b")],
            }],
            expected_message: concat!(
                "1 upstream model this build reads doesn't exist in the warehouse\n",
                "  raw\n",
                "\n",
                "  Build it too:  add + before your selection",
            ),
        },
        BuildabilityTestCase {
            description: "more misses than shown, with clone origins and a non-default target",
            selected: vec![model("report")],
            upstream: HashMap::from([(
                model("report"),
                ["f", "a", "e", "b", "d", "c"]
                    .map(model)
                    .into_iter()
                    .chain([key("seed", "codes")])
                    .collect(),
            )]),
            available: AvailableUpstreams::default(),
            origins: HashMap::new(),
            fixes: MissingUpstreamFixes {
                target: Some("dev".to_owned()),
                origins: vec!["prod".to_owned(), "staging".to_owned()],
                deferrable: vec!["prod".to_owned()],
                clone_to: Some("dev".to_owned()),
                deferred_to: None,
            },
            expected_missing: ["a", "b", "c", "d", "e", "f"]
                .map(model)
                .into_iter()
                .chain([key("seed", "codes")])
                .map(|key| MissingUpstream {
                    key,
                    required_by: vec![model("report")],
                })
                .collect(),
            expected_message: concat!(
                "7 upstream models and seeds this build reads don't exist in target 'dev'\n",
                "  a\n  b\n  c\n  d\n  e\n",
                "  ... 2 more (sqb plan --json lists all)\n",
                "\n",
                "  If they exist in prod:\n",
                "    read them from it for this run:  --defer-to prod\n",
                "    copy them into this target:      sqb clone --from prod --to dev -s a b c d e f codes\n",
                "  If they exist in staging:\n",
                "    copy them into this target:      sqb clone --from staging --to dev -s a b c d e f codes\n",
                "  Or build them too:                 add + before your selection",
            ),
        },
        BuildabilityTestCase {
            description: "deferring reads models and seeds only from the deferred target",
            selected: vec![model("report")],
            upstream: HashMap::from([(
                model("report"),
                vec![model("dev_only"), model("prod_only"), key("seed", "codes")],
            )]),
            available: AvailableUpstreams {
                existing_relations: names(&["dev_only", "codes"]),
                deferred_relations: Some(names(&["prod_only", "codes"])),
                ..AvailableUpstreams::default()
            },
            origins: HashMap::new(),
            fixes: MissingUpstreamFixes {
                target: Some("dev".to_owned()),
                deferred_to: Some("prod".to_owned()),
                ..MissingUpstreamFixes::default()
            },
            expected_missing: vec![MissingUpstream {
                key: model("dev_only"),
                required_by: vec![model("report")],
            }],
            expected_message: concat!(
                "1 upstream model this build reads doesn't exist in target 'prod'\n",
                "  dev_only\n",
                "\n",
                "  Build it too:  add + before your selection",
            ),
        },
        BuildabilityTestCase {
            description: "a function the build doesn't select is left to the run, since functions aren't relations",
            selected: vec![model("report")],
            upstream: HashMap::from([(
                model("report"),
                vec![
                    model("dev_only"),
                    key("udf", "parse_sku"),
                    key("table_fn", "explode_sku"),
                ],
            )]),
            available: AvailableUpstreams {
                existing_relations: names(&["dev_only"]),
                deferred_relations: Some(HashSet::new()),
                ..AvailableUpstreams::default()
            },
            origins: HashMap::new(),
            fixes: MissingUpstreamFixes {
                target: Some("dev".to_owned()),
                deferred_to: Some("prod".to_owned()),
                ..MissingUpstreamFixes::default()
            },
            expected_missing: vec![MissingUpstream {
                key: model("dev_only"),
                required_by: vec![model("report")],
            }],
            expected_message: concat!(
                "1 upstream model this build reads doesn't exist in target 'prod'\n",
                "  dev_only\n",
                "\n",
                "  Build it too:  add + before your selection",
            ),
        },
        BuildabilityTestCase {
            description: "a load's dependencies only order it, so only the model's read is missing",
            selected: vec![key("load", "shop"), model("report")],
            upstream: HashMap::from([
                (
                    key("load", "shop"),
                    vec![model("prep"), key("asset", "export")],
                ),
                (model("report"), vec![model("raw"), key("source", "orders")]),
            ]),
            available: AvailableUpstreams::default(),
            origins: HashMap::new(),
            fixes: MissingUpstreamFixes::default(),
            expected_missing: vec![MissingUpstream {
                key: model("raw"),
                required_by: vec![model("report")],
            }],
            expected_message: concat!(
                "1 upstream model this build reads doesn't exist in the warehouse\n",
                "  raw\n",
                "\n",
                "  Build it too:  add + before your selection",
            ),
        },
        BuildabilityTestCase {
            description: "only an audit read requires the upstream",
            selected: vec![model("a")],
            upstream: HashMap::from([(model("a"), vec![model("lookup")])]),
            available: AvailableUpstreams::default(),
            origins: HashMap::from([(
                (model("a"), model("lookup")),
                "audit 'check' on 'a' reads 'lookup'".to_owned(),
            )]),
            fixes: MissingUpstreamFixes::default(),
            expected_missing: vec![MissingUpstream {
                key: model("lookup"),
                required_by: vec![model("a")],
            }],
            expected_message: "cannot build selected scope: audit 'check' on 'a' reads 'lookup', which is not selected and does not exist in the warehouse; select it or build it first",
        },
    ];
    for test_case in test_cases {
        let missing = missing_upstreams(
            &test_case.selected,
            &test_case.upstream,
            &test_case.available,
        );
        assert_eq!(
            (
                missing_upstream_message(&missing, &test_case.origins, &test_case.fixes),
                missing
            ),
            (
                test_case.expected_message.to_owned(),
                test_case.expected_missing
            ),
            "{}",
            test_case.description
        );
    }
}
