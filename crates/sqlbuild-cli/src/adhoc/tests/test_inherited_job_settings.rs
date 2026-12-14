//! A command that names a job and starts from a past run's settings is refused when they set something differently, and a run without reported settings can't be started from.

use std::collections::BTreeMap;

use serde_json::json;
use sqlbuild_orchestration::runs::models::PastRunResults;
use sqlbuild_orchestration::runs::types::PastRuns;

use crate::adhoc::tests::helpers::{jobs_publication, past_runs_with_settings, planned};
use crate::adhoc::tests::test_types::{InheritedJobSettingsTestCase, ReportedSettingsTestCase};

#[test]
fn given_a_command_naming_a_job_and_a_past_run_when_they_set_something_differently_then_it_is_refused()
 {
    let test_cases = [
        InheritedJobSettingsTestCase {
            description: "a job and the run's failures as two selectors",
            command: &["build", "--select", "job:south", "failed:01a1d3b9"],
            expected_refusal: Some("which set --vars differently from the job"),
            expected_offers_no_inherit: true,
        },
        InheritedJobSettingsTestCase {
            description: "a job intersected with the run's failures",
            command: &["build", "--select", "job:south,failed:01a1d3b9"],
            expected_refusal: Some("which set --vars differently from the job"),
            expected_offers_no_inherit: true,
        },
        InheritedJobSettingsTestCase {
            description: "a group one of whose jobs sets a node setting differently",
            command: &["build", "--select", "job_group:reports", "failed:01a1d3b9"],
            expected_refusal: Some("which set --full-refresh differently from the job"),
            expected_offers_no_inherit: true,
        },
        InheritedJobSettingsTestCase {
            description: "a group whose jobs disagree with each other, which the run's settings can't settle",
            command: &["build", "--select", "job_group:split", "failed:01a1d3b9"],
            expected_refusal: Some("S027"),
            expected_offers_no_inherit: false,
        },
        InheritedJobSettingsTestCase {
            description: "a job that sets a node setting differently",
            command: &["build", "--select", "job:keep_orders", "failed:01a1d3b9"],
            expected_refusal: Some("which set --full-refresh differently from the job"),
            expected_offers_no_inherit: true,
        },
        InheritedJobSettingsTestCase {
            description: "a job whose cursor window takes other flags than the run's",
            command: &["build", "--select", "job:dated", "failed:02b2e4c0"],
            expected_refusal: Some(
                "which set --end-cursor-int, --start-cursor-int differently from the job",
            ),
            expected_offers_no_inherit: true,
        },
        InheritedJobSettingsTestCase {
            description: "a job whose cursor window is the run's",
            command: &["build", "--select", "job:same_window", "failed:02b2e4c0"],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
        InheritedJobSettingsTestCase {
            description: "a job whose timestamp window is the run's instant, spelled with Z rather than an offset",
            command: &["build", "--select", "job:dated", "failed:03c3f5d1"],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
        InheritedJobSettingsTestCase {
            description: "a job whose timestamp window has a zone where the run's has none",
            command: &["build", "--select", "job:dated", "failed:04d4a6e2"],
            expected_refusal: Some(
                "which set --end-cursor-ts, --start-cursor-ts differently from the job",
            ),
            expected_offers_no_inherit: true,
        },
        InheritedJobSettingsTestCase {
            description: "a job whose settings the run keeps, its vars among the run's",
            command: &["build", "--select", "job:nightly", "failed:01a1d3b9"],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
        InheritedJobSettingsTestCase {
            description: "the command gives the setting itself",
            command: &[
                "build",
                "--select",
                "job:south",
                "failed:01a1d3b9",
                "--vars",
                r#"{"region": "west"}"#,
            ],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
        InheritedJobSettingsTestCase {
            description: "--no-inherit starts from the job alone",
            command: &[
                "build",
                "--select",
                "job:south",
                "failed:01a1d3b9",
                "--no-inherit",
            ],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
        InheritedJobSettingsTestCase {
            description: "a past run and a model, without a job",
            command: &["build", "--select", "orders", "failed:01a1d3b9"],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
    ];
    let publication = jobs_publication();
    let past = past_runs_with_settings();
    for test_case in test_cases {
        let refusal: String = planned(publication.as_ref(), test_case.command, &past)
            .err()
            .unwrap_or_default();
        let named: Option<&str> = test_case
            .expected_refusal
            .filter(|fragment| refusal.contains(fragment));
        assert_eq!(
            (
                refusal.is_empty(),
                named,
                refusal.contains("--no-inherit"),
                test_case.expected_offers_no_inherit
                    && (refusal.contains("\"south\"") || refusal.contains("\"eu\"")),
            ),
            (
                test_case.expected_refusal.is_none(),
                test_case.expected_refusal,
                test_case.expected_offers_no_inherit,
                false,
            ),
            "{}: {refusal}",
            test_case.description
        );
    }
}

#[test]
fn given_a_past_run_as_a_server_reports_it_when_a_command_starts_from_it_then_missing_settings_are_refused()
 {
    let test_cases = [
        ReportedSettingsTestCase {
            description: "an older server leaves the settings out",
            run: r#"{"run_id":"01a1d3b9-0000-7000-8000-000000000000","selected":["model:customers"],"failed":["model:customers"],"skipped":[]}"#,
            command: &["build", "--select", "failed:01a1d3b9"],
            expected_refusal: Some("run 01a1d3b9 has no recorded settings"),
            expected_offers_no_inherit: true,
        },
        ReportedSettingsTestCase {
            description: "--no-inherit selects from it all the same",
            run: r#"{"run_id":"01a1d3b9-0000-7000-8000-000000000000","selected":["model:customers"],"failed":["model:customers"],"skipped":[]}"#,
            command: &["build", "--select", "failed:01a1d3b9", "--no-inherit"],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
        ReportedSettingsTestCase {
            description: "a run launched without settings reports them empty",
            run: r#"{"run_id":"01a1d3b9-0000-7000-8000-000000000000","selected":["model:customers"],"failed":["model:customers"],"skipped":[],"settings":{}}"#,
            command: &["build", "--select", "failed:01a1d3b9"],
            expected_refusal: None,
            expected_offers_no_inherit: false,
        },
    ];
    let publication = jobs_publication();
    for test_case in test_cases {
        let run: PastRunResults = serde_json::from_str(test_case.run).expect("past run");
        let past = PastRuns::from([("01a1d3b9".to_owned(), run)]);
        let refusal: String = planned(publication.as_ref(), test_case.command, &past)
            .err()
            .unwrap_or_default();
        let named: Option<&str> = test_case
            .expected_refusal
            .filter(|fragment| refusal.contains(fragment));
        assert_eq!(
            (refusal.is_empty(), named, refusal.contains("--no-inherit")),
            (
                test_case.expected_refusal.is_none(),
                test_case.expected_refusal,
                test_case.expected_offers_no_inherit,
            ),
            "{}: {refusal}",
            test_case.description
        );
    }
    let empty = PastRunResults {
        settings: Some(BTreeMap::new()),
        ..PastRunResults::default()
    };
    assert_eq!(
        serde_json::to_value(&empty).expect("serialized")["settings"],
        json!({}),
        "a server sends a run's empty settings, so a client tells them from settings it can't report"
    );
}
