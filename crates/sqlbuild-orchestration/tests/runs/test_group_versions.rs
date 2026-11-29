//! A group member starts on the newest published version unless its group pins one, and marks the inputs an earlier member built on an older version that changed since.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::credentials::tests::location_helpers::create_location;
use crate::runs::main::{
    execution::advance_groups::advance_groups, execution::claim_next_run::claim_next_run,
    listings::list_runs::list_runs, requests::request_job_run::request_job_run,
};
use crate::runs::models::VersionPolicy;
use crate::runs::models::{JobRunRequest, RunRecord};
use crate::runs::tests::claim_helpers::succeed;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::GroupVersionTestCase;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_a_new_version_published_mid_group_run_when_a_later_member_starts_then_it_runs_the_newest_and_marks_stale_inputs_unless_pinned()
 {
    let test_cases = [
        GroupVersionTestCase {
            description: "SQLite newest version",
            backend: Backend::Sqlite,
            pin_version: false,
            expected_policy: VersionPolicy::Newest,
            expected_generation: 2,
            expected_stale_reads: &[("customers", 1, 2, true)],
        },
        GroupVersionTestCase {
            description: "PostgreSQL newest version",
            backend: Backend::Postgres,
            pin_version: false,
            expected_policy: VersionPolicy::Newest,
            expected_generation: 2,
            expected_stale_reads: &[("customers", 1, 2, true)],
        },
        GroupVersionTestCase {
            description: "SQLite pinned version",
            backend: Backend::Sqlite,
            pin_version: true,
            expected_policy: VersionPolicy::Pinned,
            expected_generation: 1,
            expected_stale_reads: &[],
        },
        GroupVersionTestCase {
            description: "PostgreSQL pinned version",
            backend: Backend::Postgres,
            pin_version: true,
            expected_policy: VersionPolicy::Pinned,
            expected_generation: 1,
            expected_stale_reads: &[],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location: Uuid = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let mut input = snapshot(location);
            input.nodes.get_mut("orders").expect("orders").definition["deps"] =
                json!(["customers"]);
            input.documents.insert(
                "jobs".into(),
                json!({
                    "staging_job": {"description": "Stage customers", "selection": ["customers"]},
                    "marts_job": {"description": "Build orders", "selection": ["orders"]}
                }),
            );
            input.documents.insert(
                "groups".into(),
                json!({"nightly_job_group": {
                    "description": "Stage then build orders", "selection": ["customers", "orders"],
                    "jobs": {"staging_job": [], "marts_job": ["staging_job"]},
                    "pin_version": test_case.pin_version
                }}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let group: Uuid = Uuid::now_v7();
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: group,
                    location_id: location,
                    target: "development".into(),
                    job_key: "nightly_job_group".into(),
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
            let scope = (location, "development");
            advance_groups(store, &lease, (&limits, scope))
                .await
                .expect("start group");
            let first = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim staging")
                .expect("staging ready");
            succeed(store, &first).await;
            advance_groups(store, &lease, (&limits, scope))
                .await
                .expect("advance after staging");
            input.generation = 2;
            let customers = input.nodes.get_mut("customers").expect("customers");
            customers.raw_sql = Some("select 2 as id".into());
            customers.compiled_sql = Some("select 2 as id".into());
            publish_snapshot(store, &input).await.expect("republish");
            let second = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim marts")
                .expect("marts ready");
            let runs: Vec<RunRecord> = list_runs(store, scope, 20).await.expect("runs");
            let record = |run_id: Uuid| -> &RunRecord {
                runs.iter()
                    .find(|record| record.run_id == run_id)
                    .expect("listed run")
            };
            let marts: &RunRecord = record(second.request.run_id);
            assert_eq!(
                (
                    record(group).version_policy,
                    record(first.request.run_id).version_policy,
                    marts.snapshot_generation,
                ),
                (
                    Some(test_case.expected_policy),
                    None,
                    Some(test_case.expected_generation)
                ),
                "{}: the group's policy is listed with it, and marts starts on the expected version",
                test_case.description
            );
            let stale: Vec<(&str, i64, i64, bool)> = marts
                .stale_reads
                .iter()
                .map(|read| {
                    (
                        read.node_key.as_str(),
                        read.built_on_generation,
                        read.changed_in_generation,
                        read.built_by_run_id == first.request.run_id,
                    )
                })
                .collect();
            assert_eq!(
                (
                    stale.as_slice(),
                    second.request.stale_reads == marts.stale_reads
                ),
                (test_case.expected_stale_reads, true),
                "{}: marts marks customers, built on the older version, only when it runs the newer one",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
