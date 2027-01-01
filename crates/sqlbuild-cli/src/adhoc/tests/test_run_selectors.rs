use std::collections::BTreeSet;

use crate::adhoc::constants::{ADHOC_VERBS, JANITOR_VERB};
use crate::adhoc::main::reads_past_runs::reads_past_runs;
use crate::adhoc::tests::helpers::{
    audited_orders_publication, past_runs, past_runs_with_settings,
};
use crate::adhoc::tests::test_types::{
    InheritedArgvTestCase, InheritedCommandTestCase, InheritedSettingsTestCase,
    InheritedWindowTestCase, RunSelectorIdsTestCase, RunSelectorPlanTestCase,
    RunVerbInheritanceTestCase,
};
use crate::run_selectors::main::inherited_argv::inherited_argv;
use crate::run_selectors::main::inherited_command::inherited_command;
use crate::run_selectors::models::PastRunSource;
use dagnet_cli::run_selectors::models::PastRunSettings;

#[test]
fn given_past_runs_and_audits_when_planned_then_run_and_audit_selectors_freeze_exact_keys() {
    let test_cases = [
        RunSelectorPlanTestCase {
            description: "failed: freezes the failed model and the failed end-of-build audit",
            command: &["build", "--select", "failed:01a1d3b9"],
            expected_selection: Ok(&["audit:orders_match_payments", "model:stg_orders"]),
        },
        RunSelectorPlanTestCase {
            description: "failed:+ adds what reads the failed model",
            command: &[
                "build",
                "--select",
                "failed:01a1d3b9+",
                "--exclude",
                "kind:asset",
            ],
            expected_selection: Ok(&[
                "audit:orders_match_payments",
                "model:orders",
                "model:stg_orders",
            ]),
        },
        RunSelectorPlanTestCase {
            description: "what reads a model selects no audit that reads it; only audit: and the run selectors do",
            command: &[
                "build",
                "--select",
                "stg_orders+",
                "--exclude",
                "kind:asset",
            ],
            expected_selection: Ok(&["model:orders", "model:stg_orders"]),
        },
        RunSelectorPlanTestCase {
            description: "an attached audit freezes under its target",
            command: &["build", "--select", "audit:not_null_*"],
            expected_selection: Ok(&["audit:not_null_orders_id:model:orders:order_id"]),
        },
        RunSelectorPlanTestCase {
            description: "run: less what it skipped",
            command: &[
                "build",
                "--select",
                "run:01a1d3b9",
                "--exclude",
                "skipped:01a1d3b9",
            ],
            expected_selection: Ok(&["model:customers", "model:stg_orders"]),
        },
        RunSelectorPlanTestCase {
            description: "run: of a build of orders freezes orders, not every audit sharing the name of its attached audit",
            command: &["build", "--select", "run:01a1d3c2"],
            expected_selection: Ok(&["model:orders"]),
        },
        RunSelectorPlanTestCase {
            description: "audit: still names every attached audit of that name",
            command: &["build", "--select", "audit:not_null"],
            expected_selection: Ok(&[
                "audit:not_null:model:customers:customer_id",
                "audit:not_null:model:orders:order_id",
            ]),
        },
        RunSelectorPlanTestCase {
            description: "an unknown audit is refused",
            command: &["build", "--select", "audit:orders_match_payment"],
            expected_selection: Err("unknown audit name 'orders_match_payment'"),
        },
    ];
    let publication = audited_orders_publication();
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = publication
            .plan(&command, &past_runs())
            .map(|plan| plan.selection.into_iter().collect::<Vec<String>>())
            .map_err(|error| {
                test_case
                    .expected_selection
                    .err()
                    .filter(|fragment| error.contains(fragment))
                    .unwrap_or(error.as_str())
                    .to_owned()
            });
        assert_eq!(
            actual,
            test_case
                .expected_selection
                .map(|keys| keys.iter().map(|key| (*key).to_owned()).collect())
                .map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_command_texts_when_scanned_then_the_run_ids_they_name_are_listed() {
    let test_cases = [
        RunSelectorIdsTestCase {
            description: "every run a command names, in expansions and intersections, flags ignored",
            texts: &[
                "build",
                "--select",
                "failed:01a1d3b9+",
                "--exclude",
                "skipped:01a1d3c0,tag:x",
            ],
            expected_ids: &["01a1d3b9", "01a1d3c0"],
        },
        RunSelectorIdsTestCase {
            description: "audits and jobs name no run",
            texts: &[
                "build",
                "--select",
                "audit:orders_match_payments",
                "job:carrier_sync",
            ],
            expected_ids: &[],
        },
    ];
    let publication = audited_orders_publication();
    for test_case in test_cases {
        let texts: Vec<String> = test_case
            .texts
            .iter()
            .map(|text| (*text).to_owned())
            .collect();
        assert_eq!(
            publication.run_selector_ids(&texts),
            test_case
                .expected_ids
                .iter()
                .map(|id| (*id).to_owned())
                .collect::<BTreeSet<String>>(),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_every_run_verb_that_selects_when_it_selects_from_a_past_run_then_it_starts_from_that_runs_settings()
 {
    let test_cases = [
        RunVerbInheritanceTestCase {
            description: "sqb build starts from the past run it selects from",
            command: &["build", "--select", "run:04d4a6e2"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
        RunVerbInheritanceTestCase {
            description: "sqb test starts from the past run it selects from",
            command: &["test", "--select", "run:04d4a6e2"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
        RunVerbInheritanceTestCase {
            description: "sqb seed starts from the past run it selects from",
            command: &["seed", "--select", "run:04d4a6e2"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
        RunVerbInheritanceTestCase {
            description: "sqb audit starts from the past run it selects from",
            command: &["audit", "--select", "run:04d4a6e2"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
        RunVerbInheritanceTestCase {
            description: "sqb freshness starts from the past run it selects from",
            command: &["freshness", "--select", "run:04d4a6e2"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
        RunVerbInheritanceTestCase {
            description: "sqb load starts from the past run it selects from",
            command: &["load", "--select", "run:04d4a6e2"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
        RunVerbInheritanceTestCase {
            description: "sqb clone starts from the past run it selects from",
            command: &["clone", "--select", "run:04d4a6e2", "--from", "prod"],
            expected_reads_past_runs: true,
            expected_warehouse: "BIG",
        },
    ];
    let covered: BTreeSet<&str> = test_cases
        .iter()
        .map(|test_case| test_case.command[0])
        .chain([JANITOR_VERB])
        .collect();
    assert_eq!(
        covered,
        BTreeSet::from(ADHOC_VERBS),
        "every run verb but janitor, which selects nothing, has a case"
    );
    let publication = audited_orders_publication();
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = (
            reads_past_runs(test_case.command[0]),
            publication
                .plan(&command, &past_runs_with_settings())
                .map(|plan| plan.settings.get("warehouse").cloned()),
        );
        assert_eq!(
            actual,
            (
                test_case.expected_reads_past_runs,
                Ok(Some(serde_json::json!(test_case.expected_warehouse)))
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_command_selecting_from_a_past_run_when_planned_then_it_starts_from_that_runs_settings() {
    let test_cases = [
        InheritedSettingsTestCase {
            description: "failed: takes every run-time setting the run was launched with",
            command: &["build", "--select", "failed:01a1d3b9"],
            expected_settings: Ok(
                r#"{"full_refresh":true,"vars":{"day":7,"region":"eu"},"warehouse":"BIG"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a typed --vars overrides one key and keeps the run's other vars",
            command: &[
                "build",
                "--select",
                "failed:01a1d3b9+",
                "--vars",
                r#"{"day": 30}"#,
            ],
            expected_settings: Ok(
                r#"{"full_refresh":true,"vars":{"day":30,"region":"eu"},"warehouse":"BIG"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a typed flag wins over the run's",
            command: &["build", "--select", "run:01a1d3b9", "--warehouse", "SMALL"],
            expected_settings: Ok(
                r#"{"full_refresh":true,"vars":{"day":7,"region":"eu"},"warehouse":"SMALL"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "the same run named twice is one run",
            command: &["build", "--select", "failed:01a1d3b9+,run:01a1d3b9"],
            expected_settings: Ok(
                r#"{"full_refresh":true,"vars":{"day":7,"region":"eu"},"warehouse":"BIG"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a run's cursor window carries over as its cursor flags",
            command: &["build", "--select", "failed:02b2e4c0"],
            expected_settings: Ok(
                r#"{"end_cursor_int":"9","ignore_audit_failures":true,"start_cursor_int":"1"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a typed flag the run's flag can't go with replaces it rather than refusing",
            command: &[
                "build",
                "--select",
                "failed:02b2e4c0",
                "--no-ignore-audit-failures",
            ],
            expected_settings: Ok(
                r#"{"end_cursor_int":"9","ignore_audit_failures":false,"start_cursor_int":"1"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "typed cursor bounds replace the run's whole window",
            command: &[
                "build",
                "--select",
                "failed:02b2e4c0",
                "--start-cursor",
                "3",
                "--end-cursor",
                "5",
            ],
            expected_settings: Ok(
                r#"{"end_cursor":"5","ignore_audit_failures":true,"start_cursor":"3"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "selecting from two different runs is refused, naming both",
            command: &["build", "--select", "failed:01a1d3b9", "failed:02b2e4c0"],
            expected_settings: Err("selects from runs 01a1d3b9 and 02b2e4c0"),
        },
        InheritedSettingsTestCase {
            description: "--no-inherit takes the run's nodes and only the command's own settings",
            command: &[
                "build",
                "--select",
                "failed:01a1d3b9",
                "--no-inherit",
                "--warehouse",
                "SMALL",
            ],
            expected_settings: Ok(r#"{"warehouse":"SMALL"}"#),
        },
        InheritedSettingsTestCase {
            description: "--no-inherit selects from two different runs, as it starts from neither",
            command: &[
                "build",
                "--select",
                "failed:01a1d3b9",
                "failed:02b2e4c0",
                "--no-inherit",
            ],
            expected_settings: Ok("{}"),
        },
        InheritedSettingsTestCase {
            description: "excluding a run's nodes takes none of its settings",
            command: &[
                "build",
                "--select",
                "customers",
                "--exclude",
                "failed:01a1d3b9",
            ],
            expected_settings: Ok("{}"),
        },
        InheritedSettingsTestCase {
            description: "a clone takes the run's settings it defines under its own --from",
            command: &["clone", "--select", "run:01a1d3b9", "--from", "prod"],
            expected_settings: Ok(
                r#"{"from_target":"prod","vars":{"day":7,"region":"eu"},"warehouse":"BIG"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a load takes the run's cursor window, variables and warehouse, not its full refresh",
            command: &["load", "--select", "failed:04d4a6e2"],
            expected_settings: Ok(
                r#"{"end_cursor_int":"9","load_sources":true,"run_audits":false,"run_tests":false,"start_cursor_int":"1","vars":{"day":7},"warehouse":"BIG"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a load's typed warehouse and --vars key win over the run's",
            command: &[
                "load",
                "--select",
                "failed:04d4a6e2",
                "--warehouse",
                "SMALL",
                "--vars",
                r#"{"region": "eu"}"#,
            ],
            expected_settings: Ok(
                r#"{"end_cursor_int":"9","load_sources":true,"run_audits":false,"run_tests":false,"start_cursor_int":"1","vars":{"day":7,"region":"eu"},"warehouse":"SMALL"}"#,
            ),
        },
        InheritedSettingsTestCase {
            description: "a load with --no-inherit takes none of the run's settings",
            command: &["load", "--select", "failed:04d4a6e2", "--no-inherit"],
            expected_settings: Ok(r#"{"load_sources":true,"run_audits":false,"run_tests":false}"#),
        },
        InheritedSettingsTestCase {
            description: "a seed takes the run's variables and warehouse, not its full refresh or cursor window",
            command: &["seed", "--select", "failed:04d4a6e2"],
            expected_settings: Ok(r#"{"vars":{"day":7},"warehouse":"BIG"}"#),
        },
        InheritedSettingsTestCase {
            description: "a freshness check takes the run's variables and warehouse, not its full refresh or cursor window",
            command: &["freshness", "--select", "failed:04d4a6e2"],
            expected_settings: Ok(r#"{"vars":{"day":7},"warehouse":"BIG"}"#),
        },
        InheritedSettingsTestCase {
            description: "a seed selecting from two different runs is refused, naming both",
            command: &["seed", "--select", "run:04d4a6e2", "run:02b2e4c0"],
            expected_settings: Err("selects from runs 02b2e4c0 and 04d4a6e2"),
        },
        InheritedSettingsTestCase {
            description: "a command naming no past run keeps only its own settings",
            command: &["build", "--select", "orders", "--warehouse", "SMALL"],
            expected_settings: Ok(r#"{"warehouse":"SMALL"}"#),
        },
    ];
    let publication = audited_orders_publication();
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual: Result<serde_json::Value, String> = publication
            .plan(&command, &past_runs_with_settings())
            .map(|plan| serde_json::json!(plan.settings))
            .map_err(|error| {
                test_case
                    .expected_settings
                    .err()
                    .filter(|fragment| error.contains(fragment))
                    .unwrap_or(error.as_str())
                    .to_owned()
            });
        assert_eq!(
            actual,
            test_case
                .expected_settings
                .map(|json| serde_json::from_str(json).expect("expected settings"))
                .map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_windowed_past_run_when_planned_then_only_its_window_counts_as_inherited() {
    let test_cases = [
        InheritedWindowTestCase {
            description: "a window the command doesn't type comes from the run",
            command: &["build", "--select", "failed:02b2e4c0"],
            expected_inherited: true,
        },
        InheritedWindowTestCase {
            description: "the run's own window typed back, as a rerun from the UI does, is still the run's",
            command: &[
                "build",
                "--select",
                "failed:02b2e4c0",
                "--start-cursor-int",
                "1",
                "--end-cursor-int",
                "9",
            ],
            expected_inherited: true,
        },
        InheritedWindowTestCase {
            description: "the run's timestamps typed back in another offset are its window",
            command: &[
                "build",
                "--select",
                "failed:03c3f5d1",
                "--start-cursor-ts",
                "2026-01-01T00:00:00Z",
                "--end-cursor-ts",
                "2026-01-08T00:00:00Z",
            ],
            expected_inherited: true,
        },
        InheritedWindowTestCase {
            description: "a window that moves one bound is the command's own",
            command: &[
                "build",
                "--select",
                "failed:02b2e4c0",
                "--start-cursor-int",
                "3",
                "--end-cursor-int",
                "9",
            ],
            expected_inherited: false,
        },
        InheritedWindowTestCase {
            description: "one of the run's bounds typed alone is the command's own window",
            command: &[
                "build",
                "--select",
                "failed:03c3f5d1",
                "--start-cursor-ts",
                "2026-01-01T00:00:00Z",
            ],
            expected_inherited: false,
        },
        InheritedWindowTestCase {
            description: "with --no-inherit the typed window is the command's own, even the run's",
            command: &[
                "build",
                "--select",
                "failed:02b2e4c0",
                "--no-inherit",
                "--start-cursor-int",
                "1",
                "--end-cursor-int",
                "9",
            ],
            expected_inherited: false,
        },
        InheritedWindowTestCase {
            description: "a run without a window lends none",
            command: &["build", "--select", "failed:01a1d3b9"],
            expected_inherited: false,
        },
    ];
    let publication = audited_orders_publication();
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let plan = publication
            .plan(&command, &past_runs_with_settings())
            .unwrap_or_else(|error| panic!("{}: {error}", test_case.description));
        assert_eq!(
            plan.inherited_window, test_case.expected_inherited,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_local_command_line_when_inheriting_then_only_one_naming_a_run_is_read_or_refused() {
    let test_cases = [
        InheritedArgvTestCase {
            description: "flags only the CLI's own grammar reads don't refuse a command naming no run",
            argv: &["plan", "--vars", r#"{"x": NaN}"#, "--select", "orders"],
            expected_argv: Ok(None),
        },
        InheritedArgvTestCase {
            description: "the same flags refuse a command naming a run, whose settings can't be merged",
            argv: &[
                "plan",
                "--vars",
                r#"{"x": NaN}"#,
                "--select",
                "failed:01a1d3b9",
            ],
            expected_argv: Err("--vars"),
        },
        InheritedArgvTestCase {
            description: "a run named in an attached --select= is still found, and refused the same way",
            argv: &[
                "build",
                "--select=failed:01a1d3b9",
                "--vars",
                r#"{"x": NaN}"#,
            ],
            expected_argv: Err("--vars"),
        },
        InheritedArgvTestCase {
            description: "a run named in an attached -s is still found, and refused the same way",
            argv: &["build", "-sfailed:01a1d3b9", "--vars", r#"{"x": NaN}"#],
            expected_argv: Err("--vars"),
        },
        InheritedArgvTestCase {
            description: "the same flags with --no-inherit take the run's nodes only, so nothing is refused",
            argv: &[
                "build",
                "--select",
                "failed:01a1d3b9",
                "--vars",
                r#"{"x": NaN}"#,
                "--no-inherit",
            ],
            expected_argv: Ok(None),
        },
    ];
    for test_case in test_cases {
        let argv: Vec<String> = test_case
            .argv
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = inherited_argv(&argv, || {
            PastRunSource::Unavailable("no past run is read".to_owned())
        })
        .map_err(|error| {
            test_case
                .expected_argv
                .err()
                .filter(|fragment| error.contains(fragment))
                .unwrap_or(error.as_str())
                .to_owned()
        });
        assert_eq!(
            actual,
            test_case
                .expected_argv
                .map(|argv| argv
                    .map(|tokens| tokens.iter().map(|token| (*token).to_owned()).collect()))
                .map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_abbreviated_option_before_the_verb_when_inheriting_then_the_settings_follow_the_verb() {
    let test_cases = [InheritedCommandTestCase {
        description: "an abbreviated --project-dir is skipped to find the verb",
        command: &["--project", "shop", "build", "--select", "failed:01a1d3b9"],
        expected_command: &[
            "--project",
            "shop",
            "build",
            "--warehouse=BIG",
            "--select",
            "failed:01a1d3b9",
        ],
    }];
    let run = PastRunSettings {
        run_id: "01a1d3b9".to_owned(),
        settings: std::collections::BTreeMap::from([(
            "warehouse".to_owned(),
            serde_json::json!("BIG"),
        )]),
    };
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        assert_eq!(
            inherited_command(&command, &run),
            Ok(test_case
                .expected_command
                .iter()
                .map(|token| (*token).to_owned())
                .collect::<Vec<String>>()),
            "{}",
            test_case.description
        );
    }
}
