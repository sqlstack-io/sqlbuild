//! Ad-hoc commands resolve on the server, need their own permission per gated flag and dry runs record nothing.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::check_adhoc_run::check_adhoc_run;
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{PersonRunRequest, RunCommand, RunWork};
use crate::runs::tests::helpers::{
    adhoc_check, adhoc_fixture, adhoc_launch, check_projection, json_column, launch_outcome, rows,
};
use crate::runs::tests::test_types::{AdhocCommandTestCase, AdhocPerson, ExactKeyPlanner};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::models::Parameter;

const AUDIT: &str = "SELECT event_id FROM sqb_security_audit";

#[test]
fn given_ad_hoc_commands_when_people_check_and_launch_them_then_each_gated_flag_needs_its_own_permission()
 {
    let test_cases = [
        AdhocCommandTestCase {
            description: "run.adhoc covers the resolved selection, not only its writers",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:orders", "source:shop.orders"],
            priority: 0,
            reason: "Refresh orders",
            expected_check: json!({"selection": ["model:orders", "source:shop.orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "a Developer's plain build loads the managed source a selected model reads, and its loader chain, under run.adhoc alone",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:customers"],
            priority: 0,
            reason: "Refresh customers",
            expected_check: json!({"selection": ["model:customers"], "write_set": ["model:customers", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "a build of a selected source claims it alone, as only its own loader runs",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "source:shop.customers"],
            priority: 0,
            reason: "Reload customers",
            expected_check: json!({"selection": ["source:shop.customers"], "write_set": ["source:shop.customers"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "a build that does not load sources claims only its own writers",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:customers", "--no-load-sources"],
            priority: 0,
            reason: "Refresh customers only",
            expected_check: json!({"selection": ["model:customers"], "write_set": ["model:customers"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "every gated flag is its own permission, and Developer holds none of them",
            person: AdhocPerson::Developer,
            command: &[
                "build",
                "--select",
                "model:orders",
                "--full-refresh",
                "--warehouse",
                "BUILD_XS",
            ],
            priority: 1,
            reason: "Rebuild orders now",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.rewrite_history", false], ["run.warehouse", false], ["run.prioritise", false]],
                "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.rewrite_history alone",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:orders", "--full-refresh"],
            priority: 0,
            reason: "Rebuild orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.rewrite_history", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.warehouse alone",
            person: AdhocPerson::Developer,
            command: &[
                "build",
                "--select",
                "model:orders",
                "--warehouse",
                "BUILD_XS",
            ],
            priority: 0,
            reason: "Refresh orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.warehouse", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.load for an explicit --load of the sources a model reads",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:customers", "--load"],
            priority: 0,
            reason: "Refresh customers",
            expected_check: json!({"selection": ["model:customers"], "write_set": ["model:customers", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", true], ["run.load", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.load for --reload",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:customers", "--reload"],
            priority: 0,
            reason: "Reload customers",
            expected_check: json!({"selection": ["model:customers"], "write_set": ["model:customers", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", true], ["run.load", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.load for the load verb",
            person: AdhocPerson::Developer,
            command: &["load", "--select", "source:shop.customers"],
            priority: 0,
            reason: "Load customers",
            expected_check: json!({"selection": ["source:shop.customers"], "write_set": ["source:shop.customers"],
                "permissions": [["run.adhoc", true], ["run.load", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "--load that loads no managed source needs no run.load",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:orders", "--load"],
            priority: 0,
            reason: "Refresh orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.vars",
            person: AdhocPerson::Developer,
            command: &[
                "build",
                "--select",
                "model:orders",
                "--vars",
                "{\"day\": 1}",
            ],
            priority: 0,
            reason: "Refresh orders for one day",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.vars", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Admin loads with variables, needing run.vars and run.load on the loaded source only",
            person: AdhocPerson::Admin,
            command: &[
                "load",
                "--select",
                "source:shop.customers",
                "--reload",
                "--vars",
                "{\"day\": 1}",
            ],
            priority: 0,
            reason: "Reload customers for one day",
            expected_check: json!({"selection": ["source:shop.customers"], "write_set": ["source:shop.customers"],
                "permissions": [["run.adhoc", true], ["run.vars", true], ["run.load", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.prioritise alone",
            person: AdhocPerson::Developer,
            command: &["build", "--select", "model:orders"],
            priority: 1,
            reason: "Refresh orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.prioritise", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Admin holds every gated permission",
            person: AdhocPerson::Admin,
            command: &[
                "build",
                "--select",
                "model:orders",
                "--full-refresh",
                "--warehouse",
                "BUILD_XS",
            ],
            priority: 1,
            reason: "Rebuild orders now",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.rewrite_history", true], ["run.warehouse", true], ["run.prioritise", true]],
                "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "Operator may run jobs but not ad-hoc commands",
            person: AdhocPerson::Operator,
            command: &["build", "--select", "model:orders"],
            priority: 0,
            reason: "Refresh orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "without view the dry run reveals no node, and no role is the default",
            person: AdhocPerson::Stranger,
            command: &["build", "--select", "model:orders"],
            priority: 0,
            reason: "Refresh orders",
            expected_check: json!({"selection": [], "write_set": [], "permissions": [],
                "error": "view on every node of this target is required", "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "other commands launch with their own verb and write nothing",
            person: AdhocPerson::Developer,
            command: &["test", "--select", "model:orders"],
            priority: 0,
            reason: "Check orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": [], "permissions": [["run.adhoc", true]],
                "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "a refused flag is refused before any permission",
            person: AdhocPerson::Admin,
            command: &["build", "--debug"],
            priority: 0,
            reason: "Refresh orders",
            expected_check: json!({"selection": [], "write_set": [], "permissions": [],
                "error": "--debug is not available for ad-hoc runs", "launchable": false}),
            expected_launch: Err(400),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.clone for a clone of the nodes it would copy",
            person: AdhocPerson::Developer,
            command: &["clone", "--from", "production", "model:orders"],
            priority: 0,
            reason: "Copy orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.clone", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "Admin clones the nodes it copies",
            person: AdhocPerson::Admin,
            command: &["clone", "--from", "production", "model:orders"],
            priority: 0,
            reason: "Copy orders",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true], ["run.clone", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "Admin cleans up the target, claiming every node it writes",
            person: AdhocPerson::Admin,
            command: &["janitor"],
            priority: 0,
            reason: "Clean up",
            expected_check: json!({"selection": [], "write_set": ["model:customers", "model:orders", "seed:currencies", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", true], ["run.janitor", true]], "error": null, "launchable": true}),
            expected_launch: Ok(true),
        },
        AdhocCommandTestCase {
            description: "a janitor's retention can't be checked against a publication from before the project's janitor settings were published",
            person: AdhocPerson::Admin,
            command: &["janitor", "--retention-days", "30"],
            priority: 0,
            reason: "Clean up",
            expected_check: json!({"selection": [], "write_set": [], "permissions": [],
                "error": "this publication has no janitor settings to compare with; republish the location", "launchable": false}),
            expected_launch: Err(400),
        },
        AdhocCommandTestCase {
            description: "Developer lacks run.janitor",
            person: AdhocPerson::Developer,
            command: &["janitor"],
            priority: 0,
            reason: "Clean up",
            expected_check: json!({"selection": [], "write_set": ["model:customers", "model:orders", "seed:currencies", "source:shop.accounts", "source:shop.customers"],
                "permissions": [["run.adhoc", true], ["run.janitor", false]], "error": null, "launchable": false}),
            expected_launch: Err(403),
        },
        AdhocCommandTestCase {
            description: "a launch needs a reason, which the dry run does not",
            person: AdhocPerson::Admin,
            command: &["build", "--select", "model:orders"],
            priority: 0,
            reason: " ",
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", true]], "error": null, "launchable": true}),
            expected_launch: Err(400),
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
            let mut run_ids: Vec<Uuid> = Vec::new();
            for test_case in &test_cases {
                let run_id = Uuid::now_v7();
                run_ids.push(run_id);
                let person = people.of(test_case.person);
                let audited = rows(store, AUDIT, Vec::new()).await.len();
                let check = check_adhoc_run(
                    store,
                    (&context, person),
                    &ExactKeyPlanner,
                    &adhoc_check(location_id, test_case),
                )
                .await
                .expect("dry run");
                assert_eq!(
                    (
                        check_projection(&check),
                        rows(store, AUDIT, Vec::new()).await.len()
                    ),
                    (test_case.expected_check.clone(), audited),
                    "{backend:?}: {}; a dry run records nothing",
                    test_case.description
                );
                let launched = request_person_run(
                    store,
                    (&context, person),
                    PersonRunRequest::Adhoc(
                        &ExactKeyPlanner,
                        &adhoc_launch(location_id, test_case, run_id),
                    ),
                )
                .await;
                assert_eq!(
                    launch_outcome(launched),
                    test_case.expected_launch,
                    "{backend:?}: {}",
                    test_case.description
                );
            }
            let retried = request_person_run(
                store,
                (&context, people.of(test_cases[0].person)),
                PersonRunRequest::Adhoc(
                    &ExactKeyPlanner,
                    &adhoc_launch(location_id, &test_cases[0], run_ids[0]),
                ),
            )
            .await;
            assert_eq!(
                launch_outcome(retried),
                Ok(false),
                "{backend:?}: a retry of the same run ID is not a second run"
            );
            let frozen = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(run_ids[0])],
            )
            .await;
            let frozen = json_column(&frozen[0]["request_json"]);
            assert_eq!(
                [
                    &frozen["kind"],
                    &frozen["selection"],
                    &frozen["write_set"],
                    &frozen["snapshot_id"]
                ],
                [
                    &json!("adhoc"),
                    &json!(["model:orders", "source:shop.orders"]),
                    &json!(["model:orders"]),
                    &json!(snapshot_id)
                ],
                "{backend:?}: the worker receives the exact resolved selection of the pinned publication"
            );
            let position = |verb: &str| {
                test_cases
                    .iter()
                    .position(|test_case| {
                        test_case.command[0] == verb && test_case.expected_launch.is_ok()
                    })
                    .expect("a launch of the verb")
            };
            let commands = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id IN ($1, $2, $3) ORDER BY run_id",
                vec![
                    Parameter::Id(run_ids[0]),
                    Parameter::Id(run_ids[position("load")]),
                    Parameter::Id(run_ids[position("test")]),
                ],
            )
            .await
            .iter()
            .map(|row| json_column(&row["request_json"]).get("command").cloned())
            .collect::<Vec<Option<Value>>>();
            assert_eq!(
                commands,
                vec![None, None, Some(json!("test"))],
                "{backend:?}: the worker receives the command, a load runs as a build, and a build request is serialized as before"
            );
            let listed = list_runs(store, (location_id, "development"), 100)
                .await
                .expect("list runs")
                .runs;
            let typed = [run_ids[0], run_ids[position("test")]].map(|run_id| {
                listed
                    .iter()
                    .find(|run| run.run_id == run_id)
                    .and_then(|run| run.command.clone())
            });
            assert_eq!(
                typed,
                [
                    Some(vec![
                        "build".to_owned(),
                        "--select".to_owned(),
                        "model:orders".to_owned(),
                        "source:shop.orders".to_owned()
                    ]),
                    Some(vec![
                        "test".to_owned(),
                        "--select".to_owned(),
                        "model:orders".to_owned()
                    ]),
                ],
                "{backend:?}: an ad-hoc run's record carries its command as the person typed it"
            );
            let works = [
                run_ids[0],
                run_ids[position("clone")],
                run_ids[position("janitor")],
            ]
            .map(|run_id| {
                listed
                    .iter()
                    .find(|run| run.run_id == run_id)
                    .map(|run| run.work.clone())
            });
            assert_eq!(
                works,
                [
                    Some(RunWork::default()),
                    Some(RunWork {
                        command: RunCommand::Clone,
                        clone_from: Some("production".into()),
                    }),
                    Some(RunWork {
                        command: RunCommand::Janitor,
                        clone_from: None,
                    }),
                ],
                "{backend:?}: a run's record says what it does, read from its frozen request"
            );
            let audit = rows(
                store,
                "SELECT after_json FROM sqb_security_audit WHERE action='run.adhoc_requested' \
                 ORDER BY occurred_at, event_id",
                Vec::new(),
            )
            .await;
            assert_eq!(
                audit
                    .iter()
                    .map(|row| json_column(&row["after_json"]))
                    .map(|event| json!([
                        event["verb"],
                        event["frozen"]["settings"],
                        event["request"]["reason"]
                    ]))
                    .collect::<Vec<Value>>(),
                vec![
                    json!(["build", {}, "Refresh orders"]),
                    json!(["build", {}, "Refresh customers"]),
                    json!(["build", {}, "Reload customers"]),
                    json!(["build", {"load_sources": false}, "Refresh customers only"]),
                    json!(["build", {"load_sources": true}, "Refresh orders"]),
                    json!(["load", {"reload": true, "run_audits": false, "run_tests": false, "vars": {"day": 1}}, "Reload customers for one day"]),
                    json!(["build", {"full_refresh": true, "warehouse": "BUILD_XS"}, "Rebuild orders now"]),
                    json!(["test", {}, "Check orders"]),
                    json!(["clone", {"from_target": "production"}, "Copy orders"]),
                    json!(["janitor", {}, "Clean up"]),
                ],
                "{backend:?}: each launch is audited once with its command, reason and warehouse"
            );
            close_test_store(fixture).await;
        });
    }
}
