//! A rerun a person starts from a job run's page is a run of that job, with its settings and job concurrency limits, linked to the run it reruns.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::requests::request_person_run::request_person_run;
use crate::runs::models::{AdhocRunRequest, PersonRunRequest, RunCommand};
use crate::runs::tests::helpers::{
    adhoc_build, adhoc_fixture, customers_job_rerun, customers_job_run, queue, recorded, request,
    set_node_status, with_run_ids,
};
use crate::runs::tests::test_types::{
    AdhocPerson, ExactKeyPlanner, RerunSource, RunPageRerunTestCase,
};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::models::RunKind;

/// A run of the customers job, which narrowed it, set its warehouse and took a pool slot; its source failed and its model was skipped.
const JOB_RUN: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0101;
/// An ad-hoc run of orders.
const ADHOC_RUN: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0102;
/// A run of a seed job, whose command is not a build.
const SEED_RUN: u128 = 0x01a1_e000_0000_7000_8000_0000_0000_0103;

#[test]
fn given_a_job_run_when_a_person_reruns_it_from_its_page_then_the_rerun_is_a_run_of_that_job_linked_to_it()
 {
    let test_cases = [
        RunPageRerunTestCase {
            description: "rerunning the whole run keeps its job, settings and pool",
            person: AdhocPerson::Operator,
            select: "run:{source}",
            source: RerunSource::Job,
            expected_record: customers_job_rerun(&["model:customers", "source:shop.customers"]),
        },
        RunPageRerunTestCase {
            description: "rerunning what didn't succeed keeps its job",
            person: AdhocPerson::Operator,
            select: "failed:{source}+,run:{source}",
            source: RerunSource::Job,
            expected_record: customers_job_rerun(&["model:customers", "source:shop.customers"]),
        },
        RunPageRerunTestCase {
            description: "rerunning one node of the run keeps its job",
            person: AdhocPerson::Operator,
            select: "run:{source},source:shop.customers",
            source: RerunSource::Job,
            expected_record: customers_job_rerun(&["source:shop.customers"]),
        },
        RunPageRerunTestCase {
            description: "rerunning a rerun keeps the job and the first run of the chain",
            person: AdhocPerson::Operator,
            select: "run:{source}",
            source: RerunSource::Rerun,
            expected_record: customers_job_rerun(&["model:customers", "source:shop.customers"]),
        },
        RunPageRerunTestCase {
            description: "rerunning an ad-hoc run stays ad hoc",
            person: AdhocPerson::Developer,
            select: "run:{source}",
            source: RerunSource::Adhoc,
            expected_record: adhoc_build("manual", &["model:orders"]),
        },
        RunPageRerunTestCase {
            description: "building a seed job's run is no run of that job, which only seeds",
            person: AdhocPerson::Operator,
            select: "run:{source}",
            source: RerunSource::SeedJob,
            // A build within the seed job's run reruns it, which run.rerun covers, but not as that job.
            expected_record: adhoc_build("rerun", &["seed:currencies"]),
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
            queue(store, &customers_job_run(place, JOB_RUN)).await;
            let mut adhoc = request(place, ADHOC_RUN, 0, &["model:orders"]);
            (adhoc.kind, adhoc.command) = (RunKind::Adhoc, RunCommand::Build);
            queue(store, &adhoc).await;
            let mut seeded = request(place, SEED_RUN, 0, &["seed:currencies"]);
            (seeded.kind, seeded.command, seeded.job_key) = (
                RunKind::Job,
                RunCommand::Seed,
                Some("currencies_job".into()),
            );
            queue(store, &seeded).await;
            let id = Uuid::from_u128(JOB_RUN);
            set_node_status(store, (id, "source:shop.customers"), "failed").await;
            set_node_status(store, (id, "model:customers"), "skipped").await;
            let mut sources = BTreeMap::from([
                (RerunSource::Job, Uuid::from_u128(JOB_RUN)),
                (RerunSource::Adhoc, Uuid::from_u128(ADHOC_RUN)),
                (RerunSource::SeedJob, Uuid::from_u128(SEED_RUN)),
            ]);
            for test_case in &test_cases {
                let source = sources[&test_case.source];
                let run_id = Uuid::now_v7();
                sources.entry(RerunSource::Rerun).or_insert(run_id);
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
                                "--select".into(),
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
                assert_eq!(
                    recorded(store, run_id).await,
                    with_run_ids(
                        &test_case.expected_record,
                        &[
                            ("{source}", source),
                            ("{job_run}", Uuid::from_u128(JOB_RUN))
                        ]
                    ),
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
                        command: vec![
                            "build".into(),
                            "--select".into(),
                            format!("run:{}", Uuid::from_u128(JOB_RUN)),
                        ],
                        reason: "Rerun from the run page".into(),
                        priority: 0,
                    },
                ),
            )
            .await
            .map_err(|error| ApiError::from(error).message);
            assert!(
                matches!(&refused, Err(message) if message.contains("applying job customers_job's settings needs job.run")),
                "{backend:?}: a person who may only build by hand reruns a job run's nodes but not with the job's settings: {refused:?}"
            );
            close_test_store(fixture).await;
        });
    }
}
