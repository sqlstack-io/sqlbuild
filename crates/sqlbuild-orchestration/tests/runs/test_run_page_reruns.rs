//! A rerun a person starts from a job run's page is a run of that job, with its settings and pools, linked to the run it reruns.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::errors::ApiError;
use crate::credentials::models::AuditContext;
use crate::declarations::models::PoolSlots;
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{
    AdhocRunRequest, PersonRunRequest, RunCommand, RunKind, RunNarrowing, RunRequest,
};
use crate::runs::tests::helpers::{
    adhoc_fixture, json_column, queue, request, rows, set_node_status,
};
use crate::runs::tests::test_types::{
    AdhocPerson, ExactKeyPlanner, RerunSource, RunPageRerunTestCase,
};
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::Parameter;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

/// A run of the customers job, which narrowed it, set its warehouse and took a pool slot; its source failed and its model was skipped.
const JOB_RUN: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0101;
/// An ad-hoc run of orders.
const ADHOC_RUN: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0102;

const JOB: &str = "customers_job";

/// A run of the customers job, as `request` freezes one, with the job's settings, pool and narrowing.
fn job_run(place: (Uuid, Uuid), id: u128) -> RunRequest {
    let mut past = request(place, id, 0, &["source:shop.customers", "model:customers"]);
    past.kind = RunKind::Job;
    past.job_key = Some(JOB.into());
    past.settings = BTreeMap::from([("warehouse".into(), json!("ORDERS_WH"))]);
    past.pools = BTreeMap::from([(
        "warehouse_slots".into(),
        PoolSlots {
            amount: NonZeroU32::MIN,
            limit: NonZeroU32::new(4).expect("a positive limit"),
        },
    )]);
    past.narrowing = Some(RunNarrowing {
        select: vec!["customers+".into()],
        exclude: Vec::new(),
    });
    past
}

/// What a launched run records about its job and its source, from its run row and frozen request.
async fn recorded(store: &crate::store::models::ControlStore, run_id: Uuid) -> Value {
    let row = rows(
        store,
        "SELECT kind, job_key, origin, rerun_of_run_id, parent_run_id, request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await
    .into_iter()
    .next()
    .expect("the launched run");
    let frozen = json_column(&row["request_json"]);
    json!({
        "kind": row["kind"],
        "job_key": row["job_key"],
        "origin": row["origin"],
        "rerun_of": row["rerun_of_run_id"],
        "parent": row["parent_run_id"],
        "chain": frozen.get("chain_run_id").cloned().unwrap_or(Value::Null),
        "settings": frozen["settings"],
        "pools": frozen.get("pools").cloned().unwrap_or_else(|| json!({})),
        "narrowing": frozen.get("narrowing").cloned().unwrap_or(Value::Null),
        "selection": frozen["selection"],
    })
}

#[test]
fn given_a_job_run_when_a_person_reruns_it_from_its_page_then_the_rerun_is_a_run_of_that_job_linked_to_it()
 {
    let test_cases = [
        RunPageRerunTestCase {
            description: "rerunning the whole run keeps its job, settings and pool",
            person: AdhocPerson::Operator,
            select: "run:{source}",
            source: RerunSource::Job,
            expected_of_the_job: true,
            expected_selection: &["model:customers", "source:shop.customers"],
        },
        RunPageRerunTestCase {
            description: "rerunning what didn't succeed keeps its job",
            person: AdhocPerson::Operator,
            select: "failed:{source}+,run:{source}",
            source: RerunSource::Job,
            expected_of_the_job: true,
            expected_selection: &["model:customers", "source:shop.customers"],
        },
        RunPageRerunTestCase {
            description: "rerunning one node of the run keeps its job",
            person: AdhocPerson::Operator,
            select: "run:{source},source:shop.customers",
            source: RerunSource::Job,
            expected_of_the_job: true,
            expected_selection: &["source:shop.customers"],
        },
        RunPageRerunTestCase {
            description: "rerunning a rerun keeps the job and the first run of the chain",
            person: AdhocPerson::Operator,
            select: "run:{source}",
            source: RerunSource::Rerun,
            expected_of_the_job: true,
            expected_selection: &["model:customers", "source:shop.customers"],
        },
        RunPageRerunTestCase {
            description: "rerunning an ad-hoc run stays ad hoc",
            person: AdhocPerson::Developer,
            select: "run:{source}",
            source: RerunSource::Adhoc,
            expected_of_the_job: false,
            expected_selection: &["model:orders"],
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
            let source_job = job_run(place, JOB_RUN);
            queue(store, &source_job).await;
            let mut adhoc = request(place, ADHOC_RUN, 0, &["model:orders"]);
            (adhoc.kind, adhoc.command) = (RunKind::Adhoc, RunCommand::Build);
            queue(store, &adhoc).await;
            let id = Uuid::from_u128(JOB_RUN);
            set_node_status(store, (id, "source:shop.customers"), "failed").await;
            set_node_status(store, (id, "model:customers"), "skipped").await;
            let mut first_rerun: Option<Uuid> = None;
            for test_case in &test_cases {
                let source: Uuid = match test_case.source {
                    RerunSource::Job => Uuid::from_u128(JOB_RUN),
                    RerunSource::Adhoc => Uuid::from_u128(ADHOC_RUN),
                    RerunSource::Rerun => first_rerun.expect("the first case's rerun"),
                };
                let run_id = Uuid::now_v7();
                first_rerun.get_or_insert(run_id);
                let launched = request_person_run(
                    store,
                    (&context, people.of(test_case.person)),
                    PersonRunRequest::Adhoc(
                        &ExactKeyPlanner,
                        &AdhocRunRequest {
                            run_id,
                            location_id,
                            target: "development".into(),
                            command: vec![
                                "build".into(),
                                test_case.select.replace("{source}", &source.to_string()),
                            ],
                            reason: "Rerun from the run page".into(),
                            priority: 0,
                        },
                    ),
                )
                .await;
                assert!(
                    matches!(launched, Ok(true)),
                    "{backend:?}: {}: launched, {launched:?}",
                    test_case.description
                );
                let expected = if test_case.expected_of_the_job {
                    json!({
                        "kind": "job",
                        "job_key": JOB,
                        "origin": "rerun",
                        "rerun_of": source.to_string(),
                        "parent": null,
                        "chain": Uuid::from_u128(JOB_RUN).to_string(),
                        "settings": source_job.settings,
                        "pools": source_job.pools,
                        "narrowing": source_job.narrowing,
                        "selection": test_case.expected_selection,
                    })
                } else {
                    json!({
                        "kind": "adhoc",
                        "job_key": null,
                        "origin": "manual",
                        "rerun_of": null,
                        "parent": null,
                        "chain": null,
                        "settings": {},
                        "pools": {},
                        "narrowing": null,
                        "selection": test_case.expected_selection,
                    })
                };
                assert_eq!(
                    recorded(store, run_id).await,
                    expected,
                    "{backend:?}: {}",
                    test_case.description
                );
            }
            let refused = request_person_run(
                store,
                (&context, people.of(AdhocPerson::Builder)),
                PersonRunRequest::Adhoc(
                    &ExactKeyPlanner,
                    &AdhocRunRequest {
                        run_id: Uuid::now_v7(),
                        location_id,
                        target: "development".into(),
                        command: vec!["build".into(), format!("run:{}", Uuid::from_u128(JOB_RUN))],
                        reason: "Rerun from the run page".into(),
                        priority: 0,
                    },
                ),
            )
            .await
            .map_err(|error| ApiError::from(error).message);
            assert!(
                matches!(&refused, Err(message) if message.contains(&format!("applying job {JOB}'s settings needs job.run"))),
                "{backend:?}: a person who may only build by hand reruns a job run's nodes but not with the job's settings: {refused:?}"
            );
            close_test_store(fixture).await;
        });
    }
}
