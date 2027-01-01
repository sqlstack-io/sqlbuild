//! An ad-hoc build that only reruns the runs its selectors name needs run.rerun; going beyond them needs run.adhoc.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::_helpers::requests::rerun_bounds::rerun_fit;
use crate::runs::main::requests::check_adhoc_run::check_adhoc_run;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{
    AdhocCheckRequest, AdhocRunRequest, JobRunRequest, PastRunResults, PersonRunRequest, PinnedJob,
    RerunFit, RunCommand,
};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::{
    adhoc_check, adhoc_fixture, adhoc_snapshot, beyond_rerun, check_projection, json_column, queue,
    request, rows, set_node_status,
};
use crate::runs::tests::retry_helpers::finish_as_executed;
use crate::runs::tests::test_types::{
    AdhocCommandTestCase, AdhocPerson, EndedGroupRerunTestCase, ExactKeyPlanner,
    RerunAuditTestCase, RerunScopeTestCase, RunSoFarTestCase,
};
use crate::runs::types::PastRuns;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunKind};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{Parameter, TransactionMode};

/// A job run that selected customers and its source, whose source failed and model was skipped.
const BOTH: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0001;
/// A job run that selected only the customers source, which failed.
const SOURCE_ONLY: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0002;
/// An ad-hoc run of orders.
const ADHOC: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0003;
/// A job run still under way: its customers source failed, and customers, which reads it, and orders are pending.
const UNDER_WAY: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0004;
/// A group run still under way, whose own node rows stay pending until it ends.
const GROUP_UNDER_WAY: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0005;
/// The same group under way, whose marts member runs whether or not the load failed.
const GROUP_REGARDLESS: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0006;
/// A clone job's run that copied orders.
const CLONED: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0007;
/// The run of a job a person's build naming it froze, pinning the job with the variables it gives.
const PERSON_JOB: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0008;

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
            command: &[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000001+",
            ],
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
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000002+,run:01a1e000-0000-7000-8000-000000000002",
            ],
            expected_check: json!({"selection": ["source:shop.customers"], "write_set": ["source:shop.customers"],
                "permissions": [["run.rerun", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "an Operator reruns a run's nodes without its settings under run.rerun, as --no-inherit writes nothing more",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000001+",
                "--no-inherit",
            ],
            expected_check: json!({"selection": ["model:customers", "source:shop.customers"], "write_set": CUSTOMERS_WRITES,
                "permissions": [["run.rerun", true]], "error": null, "launchable": true}),
            expected_beyond: None,
            expected_launch: Ok(true),
        },
        RerunScopeTestCase {
            description: "a person whose role may build by hand but not rerun builds a rerun under run.adhoc",
            person: AdhocPerson::Builder,
            command: &[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000001+",
            ],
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
                "--select",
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
                "--select",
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
            command: &[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000002+",
            ],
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
                "--select",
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
                "--select",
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
                "--select",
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
            command: &[
                "build",
                "--select",
                "run:01a1e000-0000-7000-8000-000000000003",
            ],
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
        RerunScopeTestCase {
            description: "an Operator is refused a build of a clone run's nodes, which a build doesn't repeat",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "--select",
                "run:01a1e000-0000-7000-8000-000000000007",
            ],
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", false]], "error": null, "launchable": false}),
            expected_beyond: Some(
                "run 01a1e000-0000-7000-8000-000000000007 was a clone run, and rerunning one needs run.adhoc",
            ),
            expected_launch: Err((
                403,
                Some(
                    "run 01a1e000-0000-7000-8000-000000000007 was a clone run, and rerunning one needs run.adhoc",
                ),
            )),
        },
        RerunScopeTestCase {
            description: "an Operator is refused a rerun of the job run a person's build of the job froze, which needs run.adhoc as rerunning that build did",
            person: AdhocPerson::Operator,
            command: &[
                "build",
                "--select",
                "run:01a1e000-0000-7000-8000-000000000008",
            ],
            expected_check: json!({"selection": ["model:orders"], "write_set": ["model:orders"],
                "permissions": [["run.adhoc", false]], "error": null, "launchable": false}),
            expected_beyond: Some(
                "run 01a1e000-0000-7000-8000-000000000008 was an ad-hoc run, and rerunning one needs run.adhoc",
            ),
            expected_launch: Err((
                403,
                Some(
                    "run 01a1e000-0000-7000-8000-000000000008 was an ad-hoc run, and rerunning one needs run.adhoc",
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
            for (id, (kind, command), nodes) in [
                (
                    BOTH,
                    (RunKind::Job, RunCommand::Build),
                    &["source:shop.customers", "model:customers"][..],
                ),
                (
                    SOURCE_ONLY,
                    (RunKind::Job, RunCommand::Build),
                    &["source:shop.customers"][..],
                ),
                (
                    ADHOC,
                    (RunKind::Adhoc, RunCommand::Build),
                    &["model:orders"][..],
                ),
                (
                    CLONED,
                    (RunKind::Job, RunCommand::Clone),
                    &["model:orders"][..],
                ),
            ] {
                let mut past = request(place, id, 0, nodes);
                (past.kind, past.command) = (kind, command);
                queue(store, &past).await;
            }
            let mut person_job = request(place, PERSON_JOB, 0, &["model:orders"]);
            (person_job.kind, person_job.job_key) = (RunKind::Job, Some("orders_job".into()));
            person_job.jobs = BTreeMap::from([(
                "orders_job".to_owned(),
                PinnedJob {
                    selection: ["model:orders".to_owned()].into(),
                    settings: BTreeMap::from([("vars".to_owned(), json!({"amount": "7"}))]),
                },
            )]);
            queue(store, &person_job).await;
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
            again.command = vec![
                "build".into(),
                "--select".into(),
                format!("run:{}", launched[0]),
            ];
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
            ..Default::default()
        },
    )]
    .into();
    let command: Vec<String> = vec!["build".into(), "--select".into(), "failed:01a1e000".into()];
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

#[test]
fn given_a_run_still_under_way_when_a_rerun_names_it_then_it_freezes_what_had_failed_and_what_that_blocks()
 {
    let job = "01a1e000-0000-7000-8000-000000000004";
    let group = "01a1e000-0000-7000-8000-000000000005";
    let test_cases = [
        RunSoFarTestCase {
            description: "failed: takes the node that had failed, not the pending ones",
            command: &[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000004",
            ],
            expected_selection: &["source:shop.customers"],
            expected_so_far: (job, 1, 1),
        },
        RunSoFarTestCase {
            description: "skipped: takes the pending node downstream of the failure, not orders, which nothing failed upstream of",
            command: &[
                "build",
                "--select",
                "skipped:01a1e000-0000-7000-8000-000000000004",
            ],
            expected_selection: &["model:customers"],
            expected_so_far: (job, 1, 1),
        },
        RunSoFarTestCase {
            description: "run: takes the run's selection as admitted, pending nodes too",
            command: &[
                "build",
                "--select",
                "run:01a1e000-0000-7000-8000-000000000004",
            ],
            expected_selection: &["model:customers", "model:orders", "source:shop.customers"],
            expected_so_far: (job, 1, 1),
        },
        RunSoFarTestCase {
            description: "a group run's failure so far is read from its member, though the group's own rows are pending",
            command: &[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000005",
            ],
            expected_selection: &["source:shop.customers"],
            expected_so_far: (group, 1, 1),
        },
        RunSoFarTestCase {
            description: "what a group's failure blocks in a member still queued is skipped:, and the rest of that member is not",
            command: &[
                "build",
                "--select",
                "skipped:01a1e000-0000-7000-8000-000000000005",
            ],
            expected_selection: &["model:customers"],
            expected_so_far: (group, 1, 1),
        },
        RunSoFarTestCase {
            description: "a member that runs whether or not what it depends on failed is not blocked by its failure",
            command: &[
                "build",
                "--select",
                "run:01a1e000-0000-7000-8000-000000000006",
            ],
            expected_selection: &["model:customers", "model:orders", "source:shop.customers"],
            expected_so_far: ("01a1e000-0000-7000-8000-000000000006", 1, 0),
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
            let operator = people.of(AdhocPerson::Operator);
            let place = (location_id, snapshot_id);
            let all = ["source:shop.customers", "model:customers", "model:orders"];
            let under_way = Uuid::from_u128(UNDER_WAY);
            let mut job_run = request(place, UNDER_WAY, 0, &all);
            job_run.kind = RunKind::Job;
            queue(store, &job_run).await;
            let mut grouped = adhoc_snapshot(location_id);
            grouped.generation = 2;
            grouped.documents.insert(
                "jobs".into(),
                json!({
                    "load_customers": {"description": "Load customers", "selection": ["source:shop.customers"]},
                    "marts": {"description": "Build customers and orders", "selection": ["model:customers", "model:orders"]},
                }),
            );
            grouped.documents.insert(
                "groups".into(),
                json!({
                    "nightly": {"description": "Load, then build", "selection": all,
                        "jobs": {"load_customers": [], "marts": ["load_customers"]}},
                    "nightly_regardless": {"description": "Load, then build anyway", "selection": all,
                        "jobs": {"load_customers": [], "marts": ["load_customers"]},
                        "dependency_failure": {"marts": "run"}},
                }),
            );
            let grouped = publish_snapshot(store, &grouped)
                .await
                .expect("publish the group");
            let mut started = vec![under_way];
            for (id, name) in [
                (GROUP_UNDER_WAY, "nightly"),
                (GROUP_REGARDLESS, "nightly_regardless"),
            ] {
                let mut group_run = request((location_id, grouped.snapshot_id), id, 0, &all);
                (group_run.kind, group_run.job_key) = (RunKind::JobGroup, Some(name.into()));
                group_run.write_set.clear();
                queue(store, &group_run).await;
                let members = rows(
                    store,
                    "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1 AND job_key='load_customers'",
                    vec![Parameter::Id(Uuid::from_u128(id))],
                )
                .await;
                let failed_member: Uuid =
                    serde_json::from_value(members[0]["run_id"].clone()).expect("member run ID");
                set_node_status(store, (failed_member, "source:shop.customers"), "failed").await;
                started.push(Uuid::from_u128(id));
                let transaction = begin(store, TransactionMode::Write).await.expect("begin");
                let (transaction, _) = query(
                    transaction,
                    "UPDATE sqb_runs SET status='failed' WHERE run_id=$1",
                    vec![Parameter::Id(failed_member)],
                )
                .await
                .expect("fail the member");
                commit(transaction).await.expect("commit");
            }
            for id in started {
                let transaction = begin(store, TransactionMode::Write).await.expect("begin");
                let (transaction, _) = query(
                    transaction,
                    "UPDATE sqb_runs SET status='running' WHERE run_id=$1",
                    vec![Parameter::Id(id)],
                )
                .await
                .expect("start the run");
                commit(transaction).await.expect("commit");
            }
            set_node_status(store, (under_way, "source:shop.customers"), "failed").await;
            let checked = |command: &'static [&'static str]| {
                let check = AdhocCommandTestCase {
                    description: "",
                    person: AdhocPerson::Operator,
                    command,
                    priority: 0,
                    reason: "Rerun what failed so far",
                    expected_check: json!(null),
                    expected_launch: Ok(true),
                };
                adhoc_check(location_id, &check)
            };
            for test_case in &test_cases {
                let check = check_adhoc_run(
                    store,
                    (&context, operator),
                    &ExactKeyPlanner,
                    &checked(test_case.command),
                )
                .await
                .expect("dry run");
                assert_eq!(
                    (
                        check.selection.clone(),
                        check
                            .still_running
                            .iter()
                            .map(|run| (run.run.as_str(), run.failed, run.skipped))
                            .collect::<Vec<_>>(),
                        check.error.clone(),
                    ),
                    (
                        test_case
                            .expected_selection
                            .iter()
                            .map(|key| (*key).to_owned())
                            .collect::<Vec<_>>(),
                        vec![test_case.expected_so_far],
                        None,
                    ),
                    "{backend:?}: {}",
                    test_case.description
                );
            }
            let rerun_id = Uuid::now_v7();
            let request = checked(&[
                "build",
                "--select",
                "failed:01a1e000-0000-7000-8000-000000000004+",
            ]);
            request_person_run(
                store,
                (&context, operator),
                PersonRunRequest::Adhoc(
                    &ExactKeyPlanner,
                    &AdhocRunRequest {
                        run_id: rerun_id,
                        location_id,
                        target: request.target.clone(),
                        command: request.command.clone(),
                        reason: "Rerun what failed so far".into(),
                        priority: 0,
                    },
                ),
            )
            .await
            .expect("launch the rerun mid-run");
            set_node_status(store, (under_way, "model:orders"), "failed").await;
            let stored = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(rerun_id)],
            )
            .await;
            assert_eq!(
                json_column(&stored[0]["request_json"])["selection"],
                json!(["model:customers", "source:shop.customers"]),
                "{backend:?}: the stored request keeps the failure and what it blocks when it was made, not orders, which failed later"
            );
            let later = check_adhoc_run(
                store,
                (&context, operator),
                &ExactKeyPlanner,
                &checked(test_cases[0].command),
            )
            .await
            .expect("dry run");
            assert_eq!(
                later.selection,
                ["model:orders", "source:shop.customers"],
                "{backend:?}: a request made after orders failed takes it too"
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_group_run_that_ended_failed_when_a_rerun_names_it_then_each_past_run_selector_reads_what_its_members_left()
 {
    let test_cases = [
        EndedGroupRerunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_group: RunStatus::Failed,
            expected_selections: vec![
                ("failed:", vec!["source:shop.customers"]),
                ("skipped:", vec!["model:customers"]),
                (
                    "run:",
                    vec!["model:customers", "model:orders", "source:shop.customers"],
                ),
            ],
        },
        EndedGroupRerunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_group: RunStatus::Failed,
            expected_selections: vec![
                ("failed:", vec!["source:shop.customers"]),
                ("skipped:", vec!["model:customers"]),
                (
                    "run:",
                    vec!["model:customers", "model:orders", "source:shop.customers"],
                ),
            ],
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "local-control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let (location_id, _, people) = adhoc_fixture(store, &context).await;
            let operator = people.of(AdhocPerson::Operator);
            let mut grouped = adhoc_snapshot(location_id);
            grouped.generation = 2;
            grouped.documents.insert(
                "jobs".into(),
                json!({
                    "load_customers": {"description": "Load customers", "selection": ["source:shop.customers"]},
                    "marts": {"description": "Build customers and orders", "selection": ["model:customers", "model:orders"]},
                }),
            );
            grouped.documents.insert(
                "groups".into(),
                json!({"nightly": {"description": "Load, then build",
                    "selection": ["model:customers", "model:orders", "source:shop.customers"],
                    "jobs": {"load_customers": [], "marts": ["load_customers"]}}}),
            );
            publish_snapshot(store, &grouped)
                .await
                .expect("publish the group");
            let group = Uuid::now_v7();
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: group,
                    location_id,
                    target: "development".into(),
                    job_key: "nightly".into(),
                    reason: "Build the nightly group".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request group");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location_id, "development");
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("start group");
            let load = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim the load")
                .expect("load ready");
            finish(store, &load, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("react to the failure");
            let marts = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim marts")
                .expect("marts runs what the failure leaves");
            finish_as_executed(store, (&marts, RunOutcome::Failed)).await;
            for _ in 0..2 {
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish group");
            }
            let status = rows(
                store,
                "SELECT status FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(group)],
            )
            .await[0]["status"]
                .clone();
            assert_eq!(
                status,
                json!(test_case.expected_group),
                "{}: the group ended",
                test_case.description
            );
            let mut selections = Vec::new();
            for (selector, _) in &test_case.expected_selections {
                let check = check_adhoc_run(
                    store,
                    (&context, operator),
                    &ExactKeyPlanner,
                    &AdhocCheckRequest {
                        location_id,
                        target: "development".into(),
                        command: vec![
                            "build".into(),
                            "--select".into(),
                            format!("{selector}{group}"),
                        ],
                        priority: 0,
                    },
                )
                .await
                .expect("dry run");
                selections.push((
                    *selector,
                    check.selection,
                    check.still_running.len(),
                    check.error,
                ));
            }
            assert_eq!(
                selections,
                test_case
                    .expected_selections
                    .iter()
                    .map(|(selector, keys)| (
                        *selector,
                        keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>(),
                        0,
                        None
                    ))
                    .collect::<Vec<_>>(),
                "{}: an ended group's selectors read the outcomes its members gave it",
                test_case.description
            );
            completed += 1;
            close_test_store(fixture).await;
        });
    }
    assert_eq!(completed, 2, "both backends run");
}
