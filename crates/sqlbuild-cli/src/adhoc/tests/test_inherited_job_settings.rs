//! A command that names a job and starts from a past run's settings is refused when they set something differently, and a run without reported settings can't be started from.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_orchestration::runs::models::{PastRunResults, PublishedJobs};
use sqlbuild_orchestration::runs::types::{PastRuns, PreparedPublication};

use crate::adhoc::main::adhoc_planner::adhoc_planner;
use crate::adhoc::tests::helpers::{past_runs_with_settings, resource};
use crate::adhoc::tests::test_types::{InheritedJobSettingsTestCase, ReportedSettingsTestCase};

/// Orders and customers with jobs whose settings run `01a1d3b9` (vars `day` 7 and `region` eu, `BIG`, a full refresh) agrees with or doesn't: `nightly` agrees, `south` sets another region, `keep_orders` no full refresh; group `reports` runs `nightly` and `keep_orders`, and group `split` runs `nightly` and `south`, which set the vars differently from each other.
fn jobs_publication() -> std::sync::Arc<dyn PreparedPublication> {
    let keys =
        |keys: &[&str]| -> BTreeSet<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
    let settings = |value: Value| -> BTreeMap<String, Value> {
        serde_json::from_value(value).expect("settings")
    };
    let jobs = PublishedJobs {
        selections: BTreeMap::from([
            ("nightly".to_owned(), keys(&["model:orders"])),
            ("south".to_owned(), keys(&["model:customers"])),
            ("keep_orders".to_owned(), keys(&["model:orders"])),
            ("reports".to_owned(), keys(&["model:orders"])),
            (
                "split".to_owned(),
                keys(&["model:customers", "model:orders"]),
            ),
        ]),
        groups: BTreeMap::from([
            (
                "reports".to_owned(),
                vec!["nightly".to_owned(), "keep_orders".to_owned()],
            ),
            (
                "split".to_owned(),
                vec!["nightly".to_owned(), "south".to_owned()],
            ),
        ]),
        settings: BTreeMap::from([
            (
                "nightly".to_owned(),
                settings(json!({"full_refresh": true, "vars": {"region": "eu"}})),
            ),
            (
                "south".to_owned(),
                settings(json!({"vars": {"region": "south"}})),
            ),
            (
                "keep_orders".to_owned(),
                settings(json!({"full_refresh": false, "vars": {"region": "eu"}})),
            ),
        ]),
        ..Default::default()
    };
    adhoc_planner().prepare(
        vec![
            resource("model:orders", &[], &[], None),
            resource("model:customers", &[], &[], None),
        ],
        jobs,
    )
}

fn planned(
    publication: &dyn PreparedPublication,
    command: &[&str],
    past: &PastRuns,
) -> Result<(), String> {
    let command: Vec<String> = command.iter().map(|token| (*token).to_owned()).collect();
    publication.plan(&command, past).map(|_| ())
}

#[test]
fn given_a_command_naming_a_job_and_a_past_run_when_they_set_something_differently_then_it_is_refused()
 {
    let test_cases = [
        InheritedJobSettingsTestCase {
            description: "a job and the run's failures as two selectors",
            command: &["build", "--select", "job:south", "failed:01a1d3b9"],
            expected: Err("which set --vars differently from the job"),
        },
        InheritedJobSettingsTestCase {
            description: "a job intersected with the run's failures",
            command: &["build", "--select", "job:south,failed:01a1d3b9"],
            expected: Err("which set --vars differently from the job"),
        },
        InheritedJobSettingsTestCase {
            description: "a group one of whose jobs sets a node setting differently",
            command: &["build", "--select", "job_group:reports", "failed:01a1d3b9"],
            expected: Err("which set --full-refresh differently from the job"),
        },
        InheritedJobSettingsTestCase {
            description: "a group whose jobs disagree with each other, which the run's settings can't settle",
            command: &["build", "--select", "job_group:split", "failed:01a1d3b9"],
            expected: Err("S027"),
        },
        InheritedJobSettingsTestCase {
            description: "a job that sets a node setting differently",
            command: &["build", "--select", "job:keep_orders", "failed:01a1d3b9"],
            expected: Err("which set --full-refresh differently from the job"),
        },
        InheritedJobSettingsTestCase {
            description: "a job whose settings the run keeps, its vars among the run's",
            command: &["build", "--select", "job:nightly", "failed:01a1d3b9"],
            expected: Ok(()),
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
            expected: Ok(()),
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
            expected: Ok(()),
        },
        InheritedJobSettingsTestCase {
            description: "a past run and a model, without a job",
            command: &["build", "--select", "orders", "failed:01a1d3b9"],
            expected: Ok(()),
        },
    ];
    let publication = jobs_publication();
    let past = past_runs_with_settings();
    for test_case in test_cases {
        let actual = planned(publication.as_ref(), test_case.command, &past);
        match test_case.expected {
            Ok(()) => assert_eq!(actual, Ok(()), "{}", test_case.description),
            Err(fragment) => {
                let refusal: String = actual.expect_err(test_case.description);
                let own_words: bool = fragment == "S027"
                    || (refusal.contains("--no-inherit")
                        && !refusal.contains("south")
                        && !refusal.contains("\"eu\""));
                assert!(
                    refusal.contains(fragment) && own_words,
                    "{}: {refusal}",
                    test_case.description
                );
            }
        }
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
            expected: Err("run 01a1d3b9 has no recorded settings"),
        },
        ReportedSettingsTestCase {
            description: "--no-inherit selects from it all the same",
            run: r#"{"run_id":"01a1d3b9-0000-7000-8000-000000000000","selected":["model:customers"],"failed":["model:customers"],"skipped":[]}"#,
            command: &["build", "--select", "failed:01a1d3b9", "--no-inherit"],
            expected: Ok(()),
        },
        ReportedSettingsTestCase {
            description: "a run launched without settings reports them empty",
            run: r#"{"run_id":"01a1d3b9-0000-7000-8000-000000000000","selected":["model:customers"],"failed":["model:customers"],"skipped":[],"settings":{}}"#,
            command: &["build", "--select", "failed:01a1d3b9"],
            expected: Ok(()),
        },
    ];
    let publication = jobs_publication();
    for test_case in test_cases {
        let run: PastRunResults = serde_json::from_str(test_case.run).expect("past run");
        let past = PastRuns::from([("01a1d3b9".to_owned(), run)]);
        let actual = planned(publication.as_ref(), test_case.command, &past);
        match test_case.expected {
            Ok(()) => assert_eq!(actual, Ok(()), "{}", test_case.description),
            Err(fragment) => {
                let refusal: String = actual.expect_err(test_case.description);
                assert!(
                    refusal.contains(fragment) && refusal.contains("--no-inherit"),
                    "{}: {refusal}",
                    test_case.description
                );
            }
        }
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
