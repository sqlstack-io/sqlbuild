//! An ad-hoc build that only reruns the runs its selectors name needs run.rerun; going beyond them needs run.adhoc.

use serde_json::json;
use uuid::Uuid;

use crate::api::errors::ApiError;
use crate::credentials::models::AuditContext;
use crate::runs::_helpers::requests::rerun_bounds::rerun_fit;
use crate::runs::main::requests::check_adhoc_run::check_adhoc_run;
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{AdhocRunRequest, PastRunResults, PersonRunRequest, RerunFit, RunKind};
use crate::runs::tests::helpers::{
    adhoc_check, adhoc_fixture, beyond_rerun, check_projection, queue, request, set_node_status,
};
use crate::runs::tests::test_types::{
    AdhocCommandTestCase, AdhocPerson, ExactKeyPlanner, RerunAuditTestCase, RerunScopeTestCase,
};
use crate::runs::types::PastRuns;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

/// A job run that selected customers and its source, whose source failed and model was skipped.
const BOTH: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0001;
/// A job run that selected only the customers source, which failed.
const SOURCE_ONLY: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0002;
/// An ad-hoc run of orders.
const ADHOC: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0003;

const CUSTOMERS_WRITES: [&str; 3] = [
    "model:customers",
    "source:shop.accounts",
    "source:shop.customers",
];

#[test]
fn given_past_runs_when_people_build_selections_that_name_them_then_run_rerun_covers_only_builds_within_them()
 {
    let test_cases = [
        RerunScopeTestCase {
            description: "an Operator reruns a run's failure and what depends on it, all inside the run, under run.rerun",
            person: AdhocPerson::Operator,
            command: &["build", "failed:01a1e000-0000-7000-8000-000000000001+"],
            expected_check: json!({"selection": ["model:customers", "source:shop.customers"], "write_set": CUSTOMERS_WRITES,
                "permissions": [["run.rerun", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "an Operator's default rerun of a failure whose descendants another job builds stays within the run, under run.rerun",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "failed:01a1e000-0000-7000-8000-000000000002+,run:01a1e000-0000-7000-8000-000000000002",
            ],
            expected_check: json!({"selection": ["source:shop.customers"], "write_set": ["source:shop.customers"],
                "permissions": [["run.rerun", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "a person whose role may build by hand but not rerun builds a rerun under run.adhoc",
            person: AdhocPerson::Builder,
            command: &["build", "failed:01a1e000-0000-7000-8000-000000000001+"],
            expected_check: json!({"selection": ["model:customers", "source:shop.customers"], "write_set": CUSTOMERS_WRITES,
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "a run named only in --exclude is not rerun, so an ad-hoc one there doesn't refuse",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "failed:01a1e000-0000-7000-8000-000000000002",
                "--exclude",
                "run:01a1e000-0000-7000-8000-000000000003",
            ],
            expected_check: json!({"selection": ["source:shop.customers"], "write_set": ["source:shop.customers"],
                "permissions": [["run.rerun", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "a Developer's refused full refresh names only the missing permission, not how it goes beyond a rerun",
            person: AdhocPerson::Developer,
            command: &[
                "build",
                "run:01a1e000-0000-7000-8000-000000000001",
                "--full-refresh",
            ],
            expected_check: json!({"selection": ["model:customers", "source:shop.customers"], "write_set": CUSTOMERS_WRITES,
                "permissions": [["run.adhoc", true], ["run.rewrite_history", false]], "error": null, "launchable": false}),
            expected_beyond: None,
            expected_launch: Err((403, None)),
        },
        RerunScopeTestCase {
            description: "an Operator is refused a descendant the run didn't select, and the refusal names it",
            person: AdhocPerson::Operator,
            command: &["build", "failed:01a1e000-0000-7000-8000-000000000002+"],
            expected_check: json!({"selection": ["model:customers", "source:shop.customers"], "write_set": CUSTOMERS_WRITES,
                "permissions": [["run.adhoc", false]], "error": null, "launchable": false}),
            expected_beyond: Some("model:customers was not in the runs it names"),
            expected_launch: Err((403, Some("model:customers was not in the runs it names"))),
        },
        RerunScopeTestCase {
            description: "an Operator is refused a full refresh of a run, and the refusal names the option",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "run:01a1e000-0000-7000-8000-000000000001",
                "--full-refresh",
            ],
            expected_check: json!({"selection": ["model:customers", "source:shop.customers"], "write_set": CUSTOMERS_WRITES,
                "permissions": [["run.adhoc", false], ["run.rewrite_history", false]], "error": null, "launchable": false}),
            expected_beyond: Some("--full-refresh changes what a rerun writes"),
            expected_launch: Err((403, Some("--full-refresh changes what a rerun writes"))),
        },
        RerunScopeTestCase {
            description: "an Operator is refused a run mixed with a selector that names no run",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "run:01a1e000-0000-7000-8000-000000000001",
                "model:orders",
            ],
            expected_check: json!({"selection": ["model:customers", "model:orders", "source:shop.customers"],
                "write_set": ["model:customers", "model:orders", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", false]], "error": null, "launchable": false}),
            expected_beyond: Some("model:orders names no run"),
            expected_launch: Err((403, Some("model:orders names no run"))),
        },
        RerunScopeTestCase {
            description: "a Developer builds the same mixed selection under run.adhoc",
            person: AdhocPerson::Developer,
            command: &[
                "build",
                "run:01a1e000-0000-7000-8000-000000000001",
                "model:orders",
            ],
            expected_check: json!({"selection": ["model:customers", "model:orders", "source:shop.customers"],
                "write_set": ["model:customers", "model:orders", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "an Operator is refused a rerun of an ad-hoc run, which needs run.adhoc as through the rerun API",
            person: AdhocPerson::Operator,
            command: &["build", "run:01a1e000-0000-7000-8000-000000000003"],
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", false]], "error": null, "launchable": false}),
            expected_beyond: Some(
                "run 01a1e000-0000-7000-8000-000000000003 was an ad-hoc run, and rerunning one needs run.adhoc",
            ),
            expected_launch: Err((
                403,
                Some(
                    "run 01a1e000-0000-7000-8000-000000000003 was an ad-hoc run, and rerunning one needs run.adhoc",
                ),
            )),
        },
    ];
    for backend in [Backend::Sqlite, Backend::Postgres] {
        run(async {
            let Some(fixture) = open_test_store(backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "local-control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let (location_id, snapshot_id, people) = adhoc_fixture(store, &context).await;
            let place = (location_id, snapshot_id);
            for (id, kind, nodes) in [
                (
                    BOTH,
                    RunKind::Job,
                    &["source:shop.customers", "model:customers"][..],
                ),
                (SOURCE_ONLY, RunKind::Job, &["source:shop.customers"][..]),
                (ADHOC, RunKind::Adhoc, &["model:orders"][..]),
            ] {
                let mut past = request(place, id, 0, nodes);
                past.kind = kind;
                queue(store, &past).await;
            }
            set_node_status(
                store,
                (Uuid::from_u128(BOTH), "source:shop.customers"),
                "failed",
            )
            .await;
            set_node_status(store, (Uuid::from_u128(BOTH), "model:customers"), "skipped").await;
            set_node_status(
                store,
                (Uuid::from_u128(SOURCE_ONLY), "source:shop.customers"),
                "failed",
            )
            .await;
            let mut launched: Vec<Uuid> = Vec::new();
            for test_case in &test_cases {
                let person = people.of(test_case.person);
                let run_id = Uuid::now_v7();
                launched.push(run_id);
                let command = AdhocCommandTestCase {
                    description: test_case.description,
                    person: test_case.person,
                    command: test_case.command,
                    priority: 0,
                    reason: "Rerun what failed",
                    expected_check: json!(null),
                    expected_launch: Ok(true),
                };
                let check = check_adhoc_run(
                    store,
                    (&context, person),
                    &ExactKeyPlanner,
                    &adhoc_check(location_id, &command),
                )
                .await
                .expect("dry run");
                assert_eq!(
                    (
                        check_projection(&check),
                        check
                            .permissions
                            .first()
                            .and_then(|permission| permission.reason.as_deref())
                            .and_then(beyond_rerun),
                    ),
                    (test_case.expected_check.clone(), test_case.expected_beyond),
                    "{backend:?}: {}",
                    test_case.description
                );
                let launched = request_person_run(
                    store,
                    (&context, person),
                    PersonRunRequest::Adhoc(
                        &ExactKeyPlanner,
                        &AdhocRunRequest {
                            run_id,
                            location_id,
                            target: "development".into(),
                            command: test_case
                                .command
                                .iter()
                                .map(|token| (*token).to_owned())
                                .collect(),
                            reason: "Rerun what failed".into(),
                            priority: 0,
                        },
                    ),
                )
                .await;
                assert_eq!(
                    launched.map_err(|error| {
                        let error = ApiError::from(error);
                        (
                            error.status.as_u16(),
                            beyond_rerun(&error.message).map(str::to_owned),
                        )
                    }),
                    test_case
                        .expected_launch
                        .map_err(|(status, how)| (status, how.map(str::to_owned))),
                    "{backend:?}: {}: the launch decides as the dry run did, and says why",
                    test_case.description
                );
            }
            let rerun = AdhocCommandTestCase {
                description: "a rerun of a rerun",
                person: AdhocPerson::Operator,
                command: &[],
                priority: 0,
                reason: "Rerun what failed again",
                expected_check: json!(null),
                expected_launch: Ok(true),
            };
            let mut again = adhoc_check(location_id, &rerun);
            again.command = vec!["build".into(), format!("run:{}", launched[0])];
            let check = check_adhoc_run(
                store,
                (&context, people.of(AdhocPerson::Operator)),
                &ExactKeyPlanner,
                &again,
            )
            .await
            .expect("dry run");
            assert_eq!(
                check_projection(&check)["permissions"],
                json!([["run.rerun", true]]),
                "{backend:?}: a rerun launched within its run is no ad-hoc run, so rerunning it needs only run.rerun"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_that_failed_an_audit_when_a_rerun_freezes_it_under_its_targets_then_it_is_compared_by_name()
 {
    let test_cases = [
        RerunAuditTestCase {
            description: "the failed audit, frozen under each of its targets, is within the run",
            selection: &[
                "audit:orders_match_payments:model:customers:order_id",
                "audit:orders_match_payments:model:orders:order_id",
            ],
            expected_within: true,
        },
        RerunAuditTestCase {
            description: "an audit the run didn't run is not",
            selection: &["audit:customers_unique:model:customers:customer_id"],
            expected_within: false,
        },
    ];
    let past: PastRuns = [(
        "01a1e000".to_owned(),
        PastRunResults {
            run_id: Uuid::from_u128(BOTH),
            selected: ["model:orders".to_owned()].into(),
            failed: ["audit:orders_match_payments".to_owned()].into(),
            skipped: Default::default(),
        },
    )]
    .into();
    let command: Vec<String> = vec!["build".into(), "failed:01a1e000".into()];
    for test_case in &test_cases {
        let frozen = request((Uuid::nil(), Uuid::nil()), ADHOC, 0, test_case.selection);
        assert_eq!(
            rerun_fit(&command, (&frozen, &past), &Default::default()) == RerunFit::Within,
            test_case.expected_within,
            "{}",
            test_case.description
        );
    }
}
