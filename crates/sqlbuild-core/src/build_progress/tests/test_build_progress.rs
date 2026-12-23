use crate::build_progress::main::batch_progress_message::batch_progress_message;
use crate::build_progress::main::format_build_footer::format_build_footer;
use crate::build_progress::main::heartbeat_interval::heartbeat_interval;
use crate::build_progress::main::heartbeat_message::heartbeat_message;
use crate::build_progress::main::progress_name_width::progress_name_width;
use crate::build_progress::main::render_build_spinner_line::render_build_spinner_line;
use crate::build_progress::main::render_failed_test_result::render_failed_test_result;
use crate::build_progress::main::render_model_result::render_model_result;
use crate::build_progress::main::scheduler_diagnostic_message::scheduler_diagnostic_message;
use crate::build_progress::models::{
    AuditResultText, BatchProgressText, BuildResultText, ErrorText, LifecycleEventText,
    LoadRowText, ModelResultText, ModelRowFacts, NameWidthInputs, NodeResultText, ProgressLayout,
    PythonNodeText, RunningNodeText, SchedulerStateText, SkipText, SpinnerRow,
};
use crate::build_progress::tests::helpers::{
    audit, failed_model, layout, model, skipped_model, test,
};
use crate::build_progress::tests::test_types::{
    BatchProgressTestCase, FailedTestTestCase, FooterTestCase, HeartbeatIntervalTestCase,
    HeartbeatTestCase, InlineErrorTestCase, ModelRowTestCase, NameWidthTestCase, SchedulerTestCase,
    SpinnerTestCase,
};
use crate::cli_text::main::format_inline_error_lines::format_inline_error_lines;
use crate::cli_text::models::CliStyle;

const PLAIN: CliStyle = CliStyle { use_color: false };

#[test]
fn given_build_results_when_formatting_footer_then_matches_python_layout() {
    let test_cases = [
        FooterTestCase {
            description: "a clean run reports success",
            result: BuildResultText {
                models: vec![model("orders", "success")],
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\n✓ Completed successfully  PASS=1  WARN=0  FAIL=0  SKIP=0  TOTAL=1  (1.50s)",
        },
        FooterTestCase {
            description: "warnings, failures and skipped nodes each get a section",
            result: BuildResultText {
                failed: true,
                models: vec![
                    ModelResultText {
                        audits: vec![audit("not_null", "warn", 2)],
                        ..model("orders", "success")
                    },
                    ModelResultText {
                        staging_relation: Some("orders__delta".to_owned()),
                        ..failed_model("customers", "boom")
                    },
                    model("payments", "skipped"),
                ],
                ..BuildResultText::default()
            },
            python: vec![PythonNodeText {
                name: "refresh".to_owned(),
                kind: "asset".to_owned(),
                status: "failed".to_owned(),
                error_message: None,
                warnings: Vec::new(),
                skip_reason: None,
            }],
            use_color: false,
            expected_text: "\nWarnings:\n\n  orders\n    audit not_null returned 2 rows\n\n\nFailures:\n\n  customers  (staging)\n    error     [E100] boom\n    delta table kept for inspection: orders__delta\n\n\nPython node failures:\n\n  asset     refresh                                            Python node failed\n\nSkipped (1):\n  1  no reason recorded: payments\n\nFailed (2):\n  ✗ customers  [E100] boom\n  ✗ refresh\n\nChecks  PASS=0  WARN=1  FAIL=0  INSUFFICIENT=0  TOTAL=1\n✗ Completed with errors  PASS=1  WARN=0  FAIL=2  SKIP=1  TOTAL=4  (1.50s)",
        },
        FooterTestCase {
            description: "unrecorded fingerprints warn with N009 while every node passes",
            result: BuildResultText {
                unrecorded_fingerprints: Some("3 not recorded".to_owned()),
                models: vec![model("orders", "success")],
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\nWarnings:\n\n  fingerprints\n    N009 3 not recorded\n\n✓ Completed with warnings  PASS=1  WARN=0  FAIL=0  SKIP=0  TOTAL=1  (1.50s)",
        },
        FooterTestCase {
            description: "unconverged retention warns with N013 while every node passes",
            result: BuildResultText {
                unreconciled_retention: Some("connection reset".to_owned()),
                models: vec![model("orders", "success")],
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\nWarnings:\n\n  retention\n    N013 connection reset\n\n✓ Completed with warnings  PASS=1  WARN=0  FAIL=0  SKIP=0  TOTAL=1  (1.50s)",
        },
        FooterTestCase {
            description: "a load: node's warnings name its kind, and a @loader's name its loader",
            result: BuildResultText {
                loads: vec![
                    LoadRowText {
                        source_name: "events".to_owned(),
                        resource_kind: "load".to_owned(),
                        status: "success".to_owned(),
                        warnings: vec!["late file".to_owned()],
                        ..LoadRowText::default()
                    },
                    LoadRowText {
                        source_name: "orders".to_owned(),
                        loader_name: "fetch_orders".to_owned(),
                        resource_kind: "loader".to_owned(),
                        status: "success".to_owned(),
                        warnings: vec!["slow page".to_owned()],
                        ..LoadRowText::default()
                    },
                ],
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\nWarnings:\n\n  events  (load)\n    late file\n\n  orders  (loader fetch_orders)\n    slow page\n\n✓ Completed with warnings  PASS=0  WARN=2  FAIL=0  SKIP=0  TOTAL=2  (1.50s)",
        },
        FooterTestCase {
            description: "a model its audit failed counts once as a node and once as a check, and both are listed",
            result: BuildResultText {
                failed: true,
                models: vec![
                    model("orders", "success"),
                    ModelResultText {
                        audits: vec![
                            audit("not_null", "pass", 0),
                            AuditResultText {
                                attached_column_name: Some("return_id".to_owned()),
                                attached_target_name: Some("returns".to_owned()),
                                ..audit("unique", "error", 25)
                            },
                        ],
                        failed_phase: Some("audit".to_owned()),
                        ..failed_model("returns", "final audit failed")
                    },
                ],
                tests: vec![test("orders_test", "pass", "pass")],
                source_audits: vec![AuditResultText {
                    attached_target_name: Some("raw_orders".to_owned()),
                    ..audit("accepted_values", "error", 1)
                }],
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\nFailures:\n\n  returns  (audit)\n    error     [E100] final audit failed\n\n\nFailed (3):\n  ✗ returns  [E100] final audit failed\n  ✗ audit unique (return_id) on returns  25 rows\n  ✗ audit accepted_values on raw_orders  1 row\n\nChecks  PASS=2  WARN=0  FAIL=2  INSUFFICIENT=0  TOTAL=4\n✗ Completed with errors  PASS=1  WARN=0  FAIL=1  SKIP=0  TOTAL=2  (1.50s)",
        },
        FooterTestCase {
            description: "skipped nodes group by cause whatever their skip mode, largest first, naming three of each",
            result: BuildResultText {
                failed: true,
                models: vec![
                    skipped_model(
                        "stg_payments",
                        "audit not_null on source raw_payments failed",
                    ),
                    skipped_model("stg_orders", "upstream raw_orders failed"),
                    skipped_model("int_orders", "upstream raw_orders failed"),
                    skipped_model("fct_orders", "upstream raw_orders failed"),
                    skipped_model("rpt_orders", "upstream raw_orders failed"),
                    skipped_model("rpt_returns", "upstream raw_orders failed"),
                ],
                seeds: vec![NodeResultText {
                    name: "order_codes".to_owned(),
                    kind: "seed".to_owned(),
                    status: "skipped".to_owned(),
                    skip_reason: Some("audit not_null on source raw_payments failed".to_owned()),
                    ..NodeResultText::default()
                }],
                loads: vec![LoadRowText {
                    source_name: "raw_order_lines".to_owned(),
                    status: "skipped".to_owned(),
                    skip: SkipText {
                        mode: Some("hard".to_owned()),
                        reason: Some("upstream raw_orders failed".to_owned()),
                    },
                    ..LoadRowText::default()
                }],
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\nSkipped (8):\n  6  upstream raw_orders failed: stg_orders, int_orders, fct_orders, +3 more\n  2  audit not_null on source raw_payments failed: stg_payments, order_codes\n\n✗ Completed with errors  PASS=0  WARN=0  FAIL=0  SKIP=8  TOTAL=8  (1.50s)",
        },
        FooterTestCase {
            description: "causes past the cap fold into one line that points to --json, counts right-aligned",
            result: BuildResultText {
                failed: true,
                models: (0..12)
                    .map(|index| {
                        skipped_model(&format!("m{index}"), &format!("upstream r{index} failed"))
                    })
                    .chain(
                        (0..9)
                            .map(|index| skipped_model(&format!("e{index}"), "upstream r0 failed")),
                    )
                    .collect(),
                ..BuildResultText::default()
            },
            python: Vec::new(),
            use_color: false,
            expected_text: "\nSkipped (21):\n  10  upstream r0 failed: m0, e0, e1, +7 more\n   1  upstream r1 failed: m1\n   1  upstream r2 failed: m2\n   1  upstream r3 failed: m3\n   1  upstream r4 failed: m4\n   1  upstream r5 failed: m5\n   1  upstream r6 failed: m6\n   1  upstream r7 failed: m7\n   1  upstream r8 failed: m8\n   1  upstream r9 failed: m9\n  2 more under 2 other causes; --json lists every one\n\n✗ Completed with errors  PASS=0  WARN=0  FAIL=0  SKIP=21  TOTAL=21  (1.50s)",
        },
    ];

    for test_case in test_cases {
        let text: String = format_build_footer(
            &test_case.result,
            &test_case.python,
            1.5,
            CliStyle {
                use_color: test_case.use_color,
            },
        );
        assert_eq!(text, test_case.expected_text, "{}", test_case.description);
    }
}

#[test]
fn given_model_result_when_rendering_then_nests_tests_audits_and_errors() {
    let test_cases = [
        ModelRowTestCase {
            description: "a passing model lists its tests and aggregated audits",
            model: ModelResultText {
                audits: vec![audit("unique", "error", 1), audit("unique", "pass", 0)],
                ..model("orders", "success")
            },
            tests: vec![test("orders_test", "pass", "pass")],
            verbose: false,
            expected_text: "  2/3  table     orders                   OK     1.23s\n         test      orders_test            PASS\n           expect  expected orders        PASS\n         audit     unique                 FAIL  1/2  1 row\n",
        },
        ModelRowTestCase {
            description: "a failed model shows its phase and wrapped coded error",
            model: failed_model("customers", "boom"),
            tests: Vec::new(),
            verbose: false,
            expected_text: "  2/3  table     customers                FAIL   1.23s  staging\n       error     [E100] boom\n",
        },
        ModelRowTestCase {
            description: "verbose output prints lifecycle SQL with a semicolon",
            model: ModelResultText {
                events: vec![LifecycleEventText::Sql("select 1  ".to_owned())],
                batch_count: Some(2),
                rows_affected: Some(12_345),
                ..model("orders", "success")
            },
            tests: Vec::new(),
            verbose: true,
            expected_text: "  2/3  table     orders                   OK     1.23s\n\n    select 1;\n\n         2 batches    12.3K rows\n",
        },
    ];

    for test_case in test_cases {
        let facts: ModelRowFacts = ModelRowFacts {
            display_type: "table".to_owned(),
            ..ModelRowFacts::default()
        };
        assert_eq!(
            render_model_result(
                (&test_case.model, &facts, &test_case.tests),
                2,
                layout(test_case.verbose),
                PLAIN
            ),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_failed_test_when_rendering_then_draws_tree_children() {
    let test_cases = [
        FailedTestTestCase {
            description: "the last expectation closes the tree",
            test: test("orders_test", "fail", "fail"),
            expected_text: "       test      orders_test              FAIL\n           \u{2514}\u{2500}\u{2500} expect  expected orders    FAIL\n",
        },
        FailedTestTestCase {
            description: "an error closes the tree after the expectations",
            test: crate::build_progress::models::TestResultText {
                error: ErrorText {
                    code: None,
                    message: Some("broken".to_owned()),
                    help: None,
                },
                ..test("orders_test", "error", "error")
            },
            expected_text: "       test      orders_test              ERROR\n           \u{251c}\u{2500}\u{2500} expect  expected orders    ERROR\n           \u{2514}\u{2500}\u{2500} error   broken\n",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            render_failed_test_result(&test_case.test, layout(false), PLAIN),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_running_node_when_drawing_spinner_then_fits_terminal() {
    let test_cases = [
        SpinnerTestCase {
            description: "a wide terminal shows the full row",
            row: SpinnerRow {
                position: 1,
                resource_kind: "table".to_owned(),
                name: "orders".to_owned(),
                message: "batch 1/2".to_owned(),
            },
            columns: 120,
            expected_text: "\r\x1b[K  1/3  table     orders  batch 1/2        \u{280b}",
        },
        SpinnerTestCase {
            description: "a narrow terminal truncates the row",
            row: SpinnerRow {
                position: 1,
                resource_kind: "table".to_owned(),
                name: "orders".to_owned(),
                message: String::new(),
            },
            columns: 24,
            expected_text: "\r\x1b[K  1/3  table     o... \u{280b}",
        },
    ];

    for test_case in test_cases {
        let layout: ProgressLayout = ProgressLayout {
            columns: test_case.columns,
            ..layout(false)
        };
        assert_eq!(
            render_build_spinner_line(&test_case.row, 0, layout, PLAIN),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_row_names_when_sizing_then_tree_children_keep_status_column() {
    let test_cases = [
        NameWidthTestCase {
            description: "short names use the minimum width",
            inputs: NameWidthInputs {
                names: vec!["orders".to_owned()],
                tree_child_names: Vec::new(),
                nested_names: Vec::new(),
            },
            expected_width: 20,
        },
        NameWidthTestCase {
            description: "expectation children add their tree indent",
            inputs: NameWidthInputs {
                names: vec!["orders".to_owned()],
                tree_child_names: vec!["a_rather_long_model_name".to_owned()],
                nested_names: Vec::new(),
            },
            expected_width: 39,
        },
        NameWidthTestCase {
            description: "a nested audit row keeps its whole name past its indent",
            inputs: NameWidthInputs {
                names: vec!["orders".to_owned()],
                tree_child_names: Vec::new(),
                nested_names: vec!["accepted_values (order_status)".to_owned()],
            },
            expected_width: 32,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            progress_name_width(&test_case.inputs),
            test_case.expected_width,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_scheduler_state_when_describing_then_flags_frontier_constraints() {
    let test_cases = [
        SchedulerTestCase {
            description: "an idle worker with only waiting nodes is frontier constrained",
            state: SchedulerStateText {
                running: 1,
                ready: 0,
                waiting: 3,
                limit: 4,
                aborted: 0,
            },
            expected_text: "Scheduler  1 running, 0 ready, 3 waiting on dependencies, limit 4  (DAG frontier constrained)",
        },
        SchedulerTestCase {
            description: "aborted nodes are reported after a stop",
            state: SchedulerStateText {
                running: 0,
                ready: 1,
                waiting: 2,
                limit: 4,
                aborted: 5,
            },
            expected_text: "Scheduler  0 running, 1 ready, 2 waiting on dependencies, 5 aborted after stop, limit 4",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            scheduler_diagnostic_message(test_case.state),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_long_error_when_wrapping_inline_then_truncates_to_two_lines() {
    let test_cases = [
        InlineErrorTestCase {
            description: "a coded error with help wraps and keeps the code first",
            error: (Some("E1"), "short", Some("do this")),
            width: 40,
            expected_lines: &["[E1] short", "= help: do this"],
        },
        InlineErrorTestCase {
            description: "hyphenated words are not split and overflow is truncated",
            error: (None, "alpha-beta-gamma delta epsilon zeta eta", None),
            width: 12,
            expected_lines: &["alpha-beta-g", "amma delt..."],
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            format_inline_error_lines(test_case.error, test_case.width, PLAIN),
            test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_completed_batch_when_describing_then_names_model_window_rows_and_time() {
    let batch = |rows_affected: Option<i64>| BatchProgressText {
        model_name: "daily_orders".to_owned(),
        batch_number: 2,
        batch_count: 12,
        window: "2024-02-01..2024-03-01".to_owned(),
        rows_affected,
        elapsed_seconds: 1.26,
    };
    let test_cases = [
        BatchProgressTestCase {
            description: "known row count",
            batch: batch(Some(40)),
            expected_text: "Batch  daily_orders  2/12  2024-02-01..2024-03-01  40 rows  1.3s",
        },
        BatchProgressTestCase {
            description: "unknown row count",
            batch: batch(None),
            expected_text: "Batch  daily_orders  2/12  2024-02-01..2024-03-01  1.3s",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            batch_progress_message(&test_case.batch),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_long_running_nodes_when_a_heartbeat_is_due_then_one_line_names_the_longest_with_known_rows()
 {
    let node = |name: &str, elapsed_seconds: u64, rows_so_far: Option<i64>| RunningNodeText {
        name: name.to_owned(),
        elapsed_seconds,
        rows_so_far,
    };
    let test_cases = [
        HeartbeatTestCase {
            description: "longest first, rows only where known",
            running: vec![
                node("raw_events", 65, Some(48_210)),
                node("stg_inventory", 130, None),
                node("stg_shipments", 110, None),
            ],
            expected_text: "… still running (3)  stg_inventory 2m10s · stg_shipments 1m50s · raw_events 1m05s (48,210 rows)",
        },
        HeartbeatTestCase {
            description: "more than three names collapse into a count",
            running: vec![
                node("a", 40, None),
                node("b", 3_725, Some(1)),
                node("c", 31, None),
                node("d", 600, None),
                node("e", 5, None),
            ],
            expected_text: "… still running (5)  b 1h02m05s (1 row) · d 10m00s · a 40s · +2 more",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            heartbeat_message(&test_case.running, PLAIN),
            test_case.expected_text,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_long_running_build_when_heartbeats_repeat_then_they_back_off_to_every_five_minutes() {
    let test_cases = [
        HeartbeatIntervalTestCase {
            description: "the first line waits for a node to pass 30 seconds",
            beats: 0,
            expected_seconds: 30,
        },
        HeartbeatIntervalTestCase {
            description: "the second comes a minute later",
            beats: 1,
            expected_seconds: 60,
        },
        HeartbeatIntervalTestCase {
            description: "the third two minutes later",
            beats: 2,
            expected_seconds: 120,
        },
        HeartbeatIntervalTestCase {
            description: "then every five minutes",
            beats: 7,
            expected_seconds: 300,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            heartbeat_interval(test_case.beats).as_secs(),
            test_case.expected_seconds,
            "{}",
            test_case.description
        );
    }
}
