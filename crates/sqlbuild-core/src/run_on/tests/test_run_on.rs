use serde_json::json;

use crate::cli_text::models::CliStyle;
use crate::run_on::_helpers::explain_rows::refusal_explain_rows;
use crate::run_on::_helpers::summary::render_refusal_summary;
use crate::run_on::main::apply_local_refusals::apply_local_refusals;
use crate::run_on::main::execution_engines::execution_engines;
use crate::run_on::main::local_refusal_report::local_refusal_report;
use crate::run_on::main::read_local_refusal::read_local_refusal;
use crate::run_on::main::refusal_causes::refusal_causes;
use crate::run_on::main::render_refusal_report::render_refusal_report;
use crate::run_on::main::resolve_run_on::resolve_run_on;
use crate::run_on::main::run_on_header::run_on_header;
use crate::run_on::main::run_on_inspection_line::run_on_inspection_line;
use crate::run_on::models::{LocalRefusal, RunOn, RunOnDecision};
use crate::run_on::tests::helpers::{
    fixable_gap_and_defect, layers, local, many_causes, read_digest, refusal_digest, refused,
    refused_in_macro_output, refused_in_macro_source, refused_with_code, run_on_document, unplaced,
};
use crate::run_on::tests::test_types::{
    CausesTestCase, EarlierRefusalTestCase, ExecutionEnginesTestCase, FullReportTestCase,
    HeaderTestCase, InspectionTestCase, JsonTestCase, LocalRefusalTestCase, LocalReportTestCase,
    ReadTestCase, RenderTestCase, ResolveTestCase, SummaryTestCase,
};

use crate::run_output::models::{ExplainRow, HeaderCause};

const PLAIN: CliStyle = CliStyle { use_color: false };
const NOUNS: (&str, &str) = ("test", "tests");

/// The summary of about thirty causes at 100 columns.
const MANY_CAUSES_SUMMARY: &str = "
Can't run locally (35 tests):
  fixable in your project: 22 · needs SQLBabel or SQLBuild: 13

Fix in your SQL (20 tests):
  SBL0003  SQLBabel can't convert FN_00 for these types                        1 test · 1 model  [1]
  SBL0003  SQLBabel can't convert FN_01 for these types                        1 test · 1 model  [2]
  SBL0003  SQLBabel can't convert FN_02 for these types                        1 test · 1 model  [3]
  SBL0003  SQLBabel can't convert FN_03 for these types                        1 test · 1 model  [1]
  SBL0003  SQLBabel can't convert FN_04 for these types                        1 test · 1 model  [2]
  SBL0003  SQLBabel can't convert FN_05 for these types                        1 test · 1 model  [3]
  +14 more causes · 14 tests
  [1] cast the operand to one of the types the label names
  [2] declare the columns' Snowflake types in `sources/*.yml`
  [3] convert the value to a wall time first with `CONVERT_TIMEZONE('UTC', col)`

Allow a known difference (2 tests):
  SBL0008  HASH gives a different value in DuckDB                              1 test · 1 model  [4]
  SBL0008  RANDOM gives a different value in DuckDB                            1 test · 1 model  [5]
  [4] allow it with `[testing.local] allow = { hash = true }`
  [5] allow it with `[testing.local] allow = { random = true }`

Tool gaps (12 tests):
           SQLBabel guard: json_fidelity, date_text_spelling +2                              4 tests
           project function: sku_family, luhn_valid                                          2 tests
  SBL0002  FN_GAP_0 has no DuckDB equivalent                                        1 test · 1 model
  SBL0002  FN_GAP_1 has no DuckDB equivalent                                        1 test · 1 model
  SBL0002  FN_GAP_2 has no DuckDB equivalent                                        1 test · 1 model
  SBL0002  FN_GAP_3 has no DuckDB equivalent                                        1 test · 1 model
  +2 more causes · 2 tests

Internal errors (1 test):
  error[SBL0008]: SQLBuild problem: SQLBabel can't convert JOIN for these types                 1 test
     = note: SQLBuild wrote this construct in the comparison it generates
     = help: allow it for local tests in sqlbuild_project.toml with
             `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe
     --> tests/sql/test_generated.yml
       = DuckDB computes its own hash, never Snowflake's

  Every cause in full: target/test-refusals.txt or --verbose; every test: --json (refusals[].tests).
";

#[test]
fn given_run_on_layers_when_resolving_then_flag_beats_target_beats_settings_beats_auto() {
    let test_cases = [
        ResolveTestCase {
            description: "nothing set is auto",
            layers: layers(None, None, None),
            expected_run_on: RunOn::Auto,
        },
        ResolveTestCase {
            description: "settings apply without a target or flag",
            layers: layers(None, None, Some("warehouse")),
            expected_run_on: RunOn::Warehouse,
        },
        ResolveTestCase {
            description: "the target replaces settings",
            layers: layers(None, Some("local"), Some("warehouse")),
            expected_run_on: RunOn::Local,
        },
        ResolveTestCase {
            description: "the flag replaces the target",
            layers: layers(Some("auto"), Some("local"), Some("warehouse")),
            expected_run_on: RunOn::Auto,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            resolve_run_on(&test_case.layers),
            test_case.expected_run_on,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_decisions_when_counting_causes_then_groups_by_code_and_construct_most_first() {
    let test_cases = [
        CausesTestCase {
            description: "every test local has no causes",
            decisions: vec![local("a")],
            expected_causes: Vec::new(),
            expected_rows: Vec::new(),
        },
        CausesTestCase {
            description: "refusals are counted per cause and listed per place",
            decisions: vec![
                local("a"),
                refused("b", "fn:HASH", 26),
                refused("c", "fn:HASH", 26),
                refused_in_macro_source("d"),
                unplaced("e"),
            ],
            expected_causes: vec![
                HeaderCause {
                    label: "fn:HASH".to_owned(),
                    count: 3,
                    detail: "SBL0008 \u{b7} 1 model".to_owned(),
                },
                HeaderCause {
                    label: "missing rule".to_owned(),
                    count: 1,
                    detail: String::new(),
                },
            ],
            expected_rows: vec![
                ExplainRow {
                    count: 2,
                    reason: "fn:HASH".to_owned(),
                    place: "sql/models/staging/stg_orders.sql:26".to_owned(),
                },
                ExplainRow {
                    count: 1,
                    reason: "fn:HASH".to_owned(),
                    place: "@sql.status_hash  sql/macros/status_hash.sql:3".to_owned(),
                },
                ExplainRow {
                    count: 1,
                    reason: "missing rule".to_owned(),
                    place: "node:method_call".to_owned(),
                },
            ],
        },
    ];
    for test_case in test_cases {
        let causes = refusal_causes(&test_case.decisions);
        let rows = refusal_explain_rows(&test_case.decisions);
        assert_eq!(
            causes, test_case.expected_causes,
            "{}",
            test_case.description
        );
        assert_eq!(rows, test_case.expected_rows, "{}", test_case.description);
    }
}

#[test]
fn given_refusals_when_rendering_report_then_groups_by_cause_and_lists_origins() {
    let test_cases = [
        RenderTestCase {
            description: "every test local prints nothing",
            decisions: vec![local("a")],
            errors: true,
            verbose: false,
            columns: 80,
            expected_text: "",
        },
        RenderTestCase {
            description: "--run-on local: one error per cause at 80 columns",
            decisions: vec![
                refused("test_stg_orders", "fn:HASH", 26),
                refused("test_daily_revenue_chain", "fn:HASH", 26),
                refused_with_code("test_customers", "fn:IS_DOUBLE", "SBL0002"),
                unplaced("test_fact_orders"),
                local("calculates_line_total_cents"),
            ],
            errors: true,
            verbose: false,
            columns: 80,
            expected_text: "\nCan't run locally (4 tests):\n  fixable in your project: 2 · needs SQLBabel or SQLBuild: 2\n\nerror[SBL0008]: HASH gives a different value in DuckDB         2 tests · 1 model\n   = note: Equal inputs still get equal hashes within one run.\n   = help: allow it for local tests in sqlbuild_project.toml with\n           `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe\n     --> sql/models/staging/stg_orders.sql:26:3\n      |\n   26 |   HASH(status) AS status_hash\n      |   ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n\nerror[SBL0002]: fn:IS_DOUBLE has no DuckDB equivalent           1 test · 1 model\n   = help: run these tests on the warehouse with --run-on auto\n     --> sql/models/staging/stg_orders.sql:40:3\n      |\n   40 |   IS_DOUBLE(payload) AS is_number\n      |   ^^^^^^^^^^^^^^^^^ no rule converts this function\n\nerror: missing rule                                                       1 test\n   └── node:method_call  1 test   test_fact_orders\n   = note: no rule converts METHOD CALL\n   = help: run these tests on the warehouse with --run-on auto\n",
        },
        RenderTestCase {
            description: "--run-on local at 160 columns",
            decisions: vec![
                refused("test_stg_orders", "fn:HASH", 26),
                refused("test_daily_revenue_chain", "fn:HASH", 26),
                refused_with_code("test_customers", "fn:IS_DOUBLE", "SBL0002"),
                unplaced("test_fact_orders"),
            ],
            errors: true,
            verbose: false,
            columns: 160,
            expected_text: "\nCan't run locally (4 tests):\n  fixable in your project: 2 · needs SQLBabel or SQLBuild: 2\n\nerror[SBL0008]: HASH gives a different value in DuckDB                                                                                         2 tests · 1 model\n   = note: Equal inputs still get equal hashes within one run.\n   = help: allow it for local tests in sqlbuild_project.toml with\n           `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe\n     --> sql/models/staging/stg_orders.sql:26:3\n      |\n   26 |   HASH(status) AS status_hash\n      |   ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n\nerror[SBL0002]: fn:IS_DOUBLE has no DuckDB equivalent                                                                                           1 test · 1 model\n   = help: run these tests on the warehouse with --run-on auto\n     --> sql/models/staging/stg_orders.sql:40:3\n      |\n   40 |   IS_DOUBLE(payload) AS is_number\n      |   ^^^^^^^^^^^^^^^^^ no rule converts this function\n\nerror: missing rule                                                                                                                                       1 test\n   └── node:method_call  1 test   test_fact_orders\n   = note: no rule converts METHOD CALL\n   = help: run these tests on the warehouse with --run-on auto\n",
        },
        RenderTestCase {
            description: "auto --verbose: the tests run on the warehouse, so each cause is a note",
            decisions: vec![
                refused("test_stg_orders", "fn:HASH", 26),
                unplaced("test_fact_orders"),
            ],
            errors: false,
            verbose: true,
            columns: 80,
            expected_text: "\nOn the warehouse (2 tests):\n\nnote[SBL0008]: HASH gives a different value in DuckDB           1 test · 1 model\n   = note: Equal inputs still get equal hashes within one run.\n   = help: allow it for local tests in sqlbuild_project.toml with\n           `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe\n     --> sql/models/staging/stg_orders.sql:26:3\n      |\n   26 |   HASH(status) AS status_hash\n      |   ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n\nnote: missing rule                                                        1 test\n   └── node:method_call  1 test   test_fact_orders\n   = note: no rule converts METHOD CALL\n",
        },
        RenderTestCase {
            description: "two places of one cause are one group with both frames",
            decisions: vec![
                refused("test_stg_orders", "fn:HASH", 26),
                refused("test_customers", "fn:HASH", 31),
            ],
            errors: true,
            verbose: false,
            columns: 80,
            expected_text: "\nCan't run locally (2 tests):\n  fixable in your project: 2 · needs SQLBabel or SQLBuild: 0\n\nerror[SBL0008]: HASH gives a different value in DuckDB\n   2 tests · 1 model · 2 places\n   = note: Equal inputs still get equal hashes within one run.\n   = help: allow it for local tests in sqlbuild_project.toml with\n           `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe\n\n   1. stg_orders  1 test\n        --> sql/models/staging/stg_orders.sql:26:3\n         |\n      26 |   HASH(status) AS status_hash\n         |   ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n\n   2. stg_orders  1 test\n        --> sql/models/staging/stg_orders.sql:31:3\n         |\n      31 |   HASH(status) AS status_hash\n         |   ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n",
        },
    ];
    for test_case in test_cases {
        let text = render_refusal_report(
            &test_case.decisions,
            (test_case.errors, test_case.verbose),
            NOUNS,
            (Some(test_case.columns), PLAIN),
        );
        assert_eq!(text, test_case.expected_text, "{}", test_case.description);
    }
}

#[test]
fn given_decision_when_inspecting_then_names_where_it_runs_and_why() {
    let test_cases = [
        InspectionTestCase {
            description: "a local test",
            decision: local("a"),
            expected_line: "  runs on: local\n",
        },
        InspectionTestCase {
            description: "a local test lists what it relied on from the project",
            decision: RunOnDecision {
                relied_on: vec!["HASH (allowed)".to_owned(), "TO_DATE (override)".to_owned()],
                ..local("c")
            },
            expected_line: "  runs on: local\n  relied on: HASH (allowed), TO_DATE (override)\n",
        },
        InspectionTestCase {
            description: "a refused test names the refusal",
            decision: refused("b", "fn:HASH", 26),
            expected_line: "  runs on: warehouse  (a known difference that isn't allowed: fn:HASH)\n",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            run_on_inspection_line(&test_case.decision),
            test_case.expected_line,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_decisions_when_adding_json_then_marks_checks_and_lists_refusals_with_tests() {
    let test_cases = [JsonTestCase {
        description: "checks name where they ran; refusals are deduplicated with their tests",
        decisions: vec![
            local("a"),
            refused("b", "fn:HASH", 26),
            refused("c", "fn:HASH", 26),
        ],
        expected_checks: json!([
            {"name": "a", "run_on": "local", "run_on_reason": null},
            {"name": "b", "run_on": "warehouse", "run_on_reason": "a known difference that isn't allowed: fn:HASH"},
            {"name": "c", "run_on": "warehouse", "run_on_reason": "a known difference that isn't allowed: fn:HASH"},
        ]),
        expected_summary: json!({"total_count": 2, "local_count": 1, "warehouse_count": 2}),
        expected_refusals: json!([{"tests": ["b", "c"], "code": "SBL0008", "line": 26}]),
    }];
    for test_case in test_cases {
        let document = run_on_document(&test_case.decisions);
        assert_eq!(
            document["checks"], test_case.expected_checks,
            "{}",
            test_case.description
        );
        assert_eq!(
            document["summary"], test_case.expected_summary,
            "{}",
            test_case.description
        );
        assert_eq!(
            refusal_digest(&document),
            test_case.expected_refusals,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_runner_json_when_reading_decisions_then_keeps_refusal_fields() {
    let test_cases = [
        ReadTestCase {
            description: "a refusal keeps its label and width",
            runner_json: r#"{"decisions": [{"name": "a", "run_on": "warehouse", "refusals": [
                {"category": "missing rule", "construct": "fn:FLATTEN", "reason": "r",
                 "code": "SBL0002", "line": 3, "column": 5, "width": 7, "notes": ["n"]}]}]}"#,
            expected_decisions: Some(vec![(Some("missing rule: fn:FLATTEN".to_owned()), 7)]),
        },
        ReadTestCase {
            description: "JSON without decisions is rejected",
            runner_json: "{}",
            expected_decisions: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            read_digest(test_case.runner_json),
            test_case.expected_decisions,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_refusal_in_macro_when_rendering_then_frames_the_macro_source_or_the_call_site() {
    let test_cases = [
        RenderTestCase {
            description: "the macro's own file holds the construct, so the frame is there",
            decisions: vec![refused_in_macro_source("test_orders")],
            errors: true,
            verbose: false,
            columns: 80,
            expected_text: "\nCan't run locally (1 test):\n  fixable in your project: 1 · needs SQLBabel or SQLBuild: 0\n\nerror[SBL0008]: HASH gives a different value in DuckDB          1 test · 1 model\n   = note: Equal inputs still get equal hashes within one run.\n   = help: allow it for local tests in sqlbuild_project.toml with\n           `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe\n    --> sql/macros/status_hash.sql:3:5\n     |\n   3 |     HASH(status)\n     |     ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n    = used by 1 model:\n      stg_orders (1)\n",
        },
        RenderTestCase {
            description: "the construct isn't in the macro's file, so the call site is framed",
            decisions: vec![refused_in_macro_output("test_orders")],
            errors: true,
            verbose: false,
            columns: 80,
            expected_text: "\nCan't run locally (1 test):\n  fixable in your project: 1 · needs SQLBabel or SQLBuild: 0\n\nerror[SBL0008]: HASH gives a different value in DuckDB          1 test · 1 model\n   = note: Equal inputs still get equal hashes within one run.\n   = help: allow it for local tests in sqlbuild_project.toml with\n           `[testing.local] allow = { hash = true }`; `sqlbabel explain hash` says when it is safe\n     --> sql/models/staging/stg_orders.sql:12:5\n      |\n   12 |   status, HASH(status) AS status_hash\n      |           ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n      = expanded from @py.status_hash at sql/models/staging/stg_orders.sql:12:5\n",
        },
    ];
    for test_case in test_cases {
        let text = render_refusal_report(
            &test_case.decisions,
            (test_case.errors, test_case.verbose),
            NOUNS,
            (Some(test_case.columns), PLAIN),
        );
        assert_eq!(text, test_case.expected_text, "{}", test_case.description);
    }
}

#[test]
fn given_a_local_test_refused_while_running_when_applied_then_auto_moves_it_and_local_keeps_it() {
    let guard = LocalRefusal {
        category: "SQLBabel guard".to_owned(),
        construct: "array_agg_order".to_owned(),
        reason: "ARRAY_AGG of several values in no defined order".to_owned(),
        width: 1,
        ..LocalRefusal::default()
    };
    let test_cases = [
        LocalRefusalTestCase {
            description: "auto runs the test on the warehouse, giving the guard as the reason",
            mode: RunOn::Auto,
            expected_decision: RunOnDecision {
                functions: Vec::new(),
                relied_on: Vec::new(),
                name: "test_orders".to_owned(),
                run_on: "warehouse".to_owned(),
                refusals: vec![guard.clone()],
            },
        },
        LocalRefusalTestCase {
            description: "local keeps the test local and lists the guard it can't run past",
            mode: RunOn::Local,
            expected_decision: RunOnDecision {
                functions: Vec::new(),
                relied_on: Vec::new(),
                name: "test_orders".to_owned(),
                run_on: "local".to_owned(),
                refusals: vec![guard.clone()],
            },
        },
    ];
    for test_case in test_cases {
        let mut decisions = vec![local("test_orders"), local("test_customers")];
        let fields = [
            ("test", "test_orders"),
            ("category", "SQLBabel guard"),
            ("construct", "array_agg_order"),
            ("reason", "ARRAY_AGG of several values in no defined order"),
        ];

        apply_local_refusals(
            &mut decisions,
            vec![read_local_refusal(
                fields
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value.to_owned()))
                    .collect(),
            )],
            test_case.mode,
        );

        assert_eq!(
            decisions,
            vec![test_case.expected_decision, local("test_customers")],
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_test_refused_before_running_when_its_run_also_refuses_then_the_first_reason_stays() {
    let before: RunOnDecision = RunOnDecision {
        run_on: "local".to_owned(),
        ..refused("test_orders", "fn:HASH", 26)
    };
    let during_run = LocalRefusal {
        category: "project function".to_owned(),
        construct: "HASH".to_owned(),
        reason: "DuckDB could not register HASH".to_owned(),
        width: 1,
        ..LocalRefusal::default()
    };
    let test_cases = [EarlierRefusalTestCase {
        description: "the earlier refusal stays; a test refused only by its run takes the run's",
        decisions: vec![before.clone(), local("test_customers")],
        during_run: during_run.clone(),
        expected_decisions: vec![
            before,
            RunOnDecision {
                refusals: vec![during_run],
                ..local("test_customers")
            },
        ],
    }];
    for test_case in test_cases {
        let refused_during_run: Vec<(String, LocalRefusal)> = test_case
            .decisions
            .iter()
            .map(|decision| (decision.name.clone(), test_case.during_run.clone()))
            .collect();
        let mut decisions = test_case.decisions;

        apply_local_refusals(&mut decisions, refused_during_run, RunOn::Local);

        assert_eq!(
            decisions, test_case.expected_decisions,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_decisions_when_building_header_then_counts_where_tests_run_by_mode() {
    let decisions: Vec<RunOnDecision> = vec![
        local("a"),
        local("b"),
        refused("c", "fn:HASH", 26),
        unplaced("d"),
    ];
    let local_refused: Vec<RunOnDecision> = decisions
        .iter()
        .cloned()
        .map(|decision| RunOnDecision {
            run_on: "local".to_owned(),
            ..decision
        })
        .collect();
    let test_cases = [
        HeaderTestCase {
            description: "auto sends refused tests to the warehouse and explains them",
            decisions: decisions.clone(),
            mode: RunOn::Auto,
            explain: true,
            expected_counts: (2, 2, 0),
            expected_causes: 2,
            expected_explain_rows: 2,
        },
        HeaderTestCase {
            description: "--run-on local runs nothing refused and lists the causes",
            decisions: local_refused,
            mode: RunOn::Local,
            explain: true,
            expected_counts: (2, 0, 2),
            expected_causes: 2,
            expected_explain_rows: 0,
        },
        HeaderTestCase {
            description: "--run-on warehouse names no causes",
            decisions: decisions
                .iter()
                .cloned()
                .map(|decision| RunOnDecision {
                    run_on: "warehouse".to_owned(),
                    refusals: Vec::new(),
                    ..decision
                })
                .collect(),
            mode: RunOn::Warehouse,
            explain: true,
            expected_counts: (0, 4, 0),
            expected_causes: 0,
            expected_explain_rows: 0,
        },
    ];
    for test_case in test_cases {
        let header = run_on_header(
            &test_case.decisions,
            (test_case.mode, test_case.explain),
            ("Tests", NOUNS),
        );
        assert_eq!(
            (
                (header.local, header.warehouse, header.not_run),
                header.causes.len(),
                header.explain.len()
            ),
            (
                test_case.expected_counts,
                test_case.expected_causes,
                test_case.expected_explain_rows
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_decisions_when_naming_engines_then_duckdb_and_the_warehouse_only_when_they_run() {
    let test_cases = [
        ExecutionEnginesTestCase {
            description: "local only names DuckDB",
            decisions: vec![local("a"), local("b")],
            mode: RunOn::Auto,
            expected_engines: Some("DuckDB"),
        },
        ExecutionEnginesTestCase {
            description: "auto with a refused test names both",
            decisions: vec![local("a"), refused("b", "fn:HASH", 3)],
            mode: RunOn::Auto,
            expected_engines: Some("DuckDB and snowflake"),
        },
        ExecutionEnginesTestCase {
            description: "local mode never names the warehouse",
            decisions: vec![local("a"), refused("b", "fn:HASH", 3)],
            mode: RunOn::Local,
            expected_engines: Some("DuckDB"),
        },
        ExecutionEnginesTestCase {
            description: "a warehouse-only run names nothing",
            decisions: vec![refused("b", "fn:HASH", 3)],
            mode: RunOn::Warehouse,
            expected_engines: None,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            execution_engines(&test_case.decisions, test_case.mode, "snowflake").as_deref(),
            test_case.expected_engines,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_many_causes_when_summarising_then_fits_one_screen_and_prints_each_help_once() {
    let test_cases = [
        SummaryTestCase {
            description: "about thirty causes at 100 columns",
            decisions: many_causes(),
            columns: 100,
            expected_text: MANY_CAUSES_SUMMARY,
            expected_max_lines: 40,
            expected_once: &[
                "cast the operand to one of the types the label names",
                "declare the columns' Snowflake types in `sources/*.yml`",
            ],
        },
        SummaryTestCase {
            description: "a test with a gap as well as a fix needs the tools; a DuckDB failure is a defect",
            decisions: fixable_gap_and_defect(),
            columns: 100,
            expected_text: "\nCan't run locally (3 tests):\n  fixable in your project: 1 · needs SQLBabel or SQLBuild: 2\n\nFix in your SQL (2 tests):\n  SBL0003  SQLBabel can't convert FN_00 for these types                       2 tests · 1 model  [1]\n  [1] cast the operand to one of the types the label names\n\nTool gaps (1 test):\n  SBL0002  FN_GAP has no DuckDB equivalent                                          1 test · 1 model\n\nDuckDB defects (1 test):\n  error: DuckDB internal error                                                                  1 test\n     └── BoundReferenceExpression should not be used here yet!  1 test   test_defect\n     = note: DuckDB defect: it failed internally on the converted SQL: BoundReferenceExpression should\n             not be used here yet!\n     = help: run these tests on the warehouse with --run-on auto\n\n  Every cause in full: target/test-refusals.txt or --verbose; every test: --json (refusals[].tests).\n",
            expected_max_lines: 40,
            expected_once: &["DuckDB defects (1 test):"],
        },
    ];

    for test_case in test_cases {
        let text = render_refusal_summary(
            &test_case.decisions,
            (NOUNS, "target/test-refusals.txt"),
            (Some(test_case.columns), PLAIN),
        );
        assert_eq!(text, test_case.expected_text, "{}", test_case.description);
        assert!(
            text.lines().count() <= test_case.expected_max_lines,
            "{}: {} lines",
            test_case.description,
            text.lines().count()
        );
        for help in test_case.expected_once {
            assert_eq!(
                text.matches(help).count(),
                1,
                "{}: {help}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_many_causes_when_reporting_in_full_then_every_cause_shows_and_shared_notes_print_once() {
    let test_cases = [FullReportTestCase {
        description: "about thirty causes in full at 100 columns",
        decisions: many_causes(),
        expected_causes: (0..20)
            .map(|index| format!("SQLBabel can't convert FN_{index:02} for these types"))
            .chain((0..6).map(|index| format!("FN_GAP_{index} has no DuckDB equivalent")))
            .collect(),
        expected_once: &["a Snowflake TIMESTAMP_TZ stores each value's own UTC offset"],
        expected_json_tests: 35,
    }];

    for test_case in test_cases {
        let text = render_refusal_report(
            &test_case.decisions,
            (true, true),
            NOUNS,
            (Some(100), PLAIN),
        );
        for cause in &test_case.expected_causes {
            assert!(text.contains(cause), "{}: {cause}", test_case.description);
        }
        for note in test_case.expected_once {
            assert_eq!(
                text.matches(note).count(),
                1,
                "{}: {note}",
                test_case.description
            );
        }
        let mut tests: Vec<String> = run_on_document(&test_case.decisions)["refusals"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .flat_map(|refusal| refusal["tests"].as_array().cloned().unwrap_or_default())
            .filter_map(|test| test.as_str().map(str::to_owned))
            .collect();
        tests.sort_unstable();
        tests.dedup();
        assert_eq!(
            tests.len(),
            test_case.expected_json_tests,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_refusals_file_when_reporting_local_refusals_then_it_holds_them_or_a_note_says_why_not() {
    let test_cases = [
        LocalReportTestCase {
            description: "a writable project gets the file and prints the summary",
            project: "writable",
            prepare: |root| std::fs::create_dir_all(root),
            expected_fragments: &["target/test-refusals.txt"],
            expected_file: true,
        },
        LocalReportTestCase {
            description: "an unwritable project prints the full report and the error",
            project: "unwritable",
            prepare: |root| std::fs::write(root, "not a directory"),
            expected_fragments: &[
                "SQLBabel can't convert FN_00 for these types",
                "note: couldn't write target/test-refusals.txt: ",
            ],
            expected_file: false,
        },
    ];

    for test_case in test_cases {
        let root = std::env::temp_dir().join(format!(
            "sqb-local-refusals-{}-{}",
            std::process::id(),
            test_case.project
        ));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&root);
        (test_case.prepare)(&root).expect("create the project");
        let decisions = many_causes();
        let text = local_refusal_report(
            &decisions,
            (false, NOUNS),
            (Some(100), PLAIN),
            (&root, "target/test-refusals.txt"),
        );
        for fragment in test_case.expected_fragments {
            assert!(
                text.contains(fragment),
                "{}: {fragment}\n{text}",
                test_case.description
            );
        }
        let file = std::fs::read_to_string(root.join("target/test-refusals.txt"));
        assert_eq!(
            file.is_ok_and(|full| full.contains("FN_19")),
            test_case.expected_file,
            "{}",
            test_case.description
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_file(&root);
    }
}
