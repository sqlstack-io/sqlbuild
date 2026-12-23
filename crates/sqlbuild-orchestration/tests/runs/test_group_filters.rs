//! A job group filtered by node runs as one run of the group: each job only its matching nodes, a job with none left out, in the order a full run keeps.

use std::collections::{BTreeMap, BTreeSet};

use futures_util::future::OptionFuture;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_core::runs::models::{NodeOutcome, RunKind, RunOrigin};
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::main::requests::request_rerun::request_rerun;
use crate::runs::models::RunNarrowing;
use crate::runs::tests::group_filter_helpers::{
    FILTER_GROUP, RECONCILE_AUDIT, claim_started, member_selections, publish_audited_filter_group,
    publish_filter_group, request_filtered_group, request_filtered_job, run_group_rounds,
    run_group_rounds_failing_audits, stored_request,
};
use crate::runs::tests::test_types::{
    GroupAuditRerunTestCase, GroupAuditSkipTestCase, GroupFailuresRerunTestCase,
    GroupFilterOrderTestCase, GroupFilterTestCase, GroupRerunLinkTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::RerunRequest;
use dagnet_server::runs::models::RunOutcome;

#[test]
fn given_a_job_group_when_a_run_filters_it_by_node_then_each_job_runs_only_its_matching_nodes_and_a_job_with_none_is_left_out()
 {
    let test_cases = [
        GroupFilterTestCase {
            description: "each job runs only its matching nodes, and a job with none is not in the run",
            select: &["orders", "customers", "products", "product_prices"],
            exclude: &[],
            expected_members: Some(&[
                ("job_a", &["orders"]),
                ("job_c", &["customers"]),
                ("job_d", &["product_prices", "products"]),
            ]),
            expected_refusal: None,
        },
        GroupFilterTestCase {
            description: "a graph operator expands, then stops at the group's edge",
            select: &["orders+"],
            exclude: &[],
            expected_members: Some(&[
                ("job_a", &["order_items", "orders"]),
                ("job_b", &["inventory"]),
                ("job_c", &["customer_notes", "customers"]),
            ]),
            expected_refusal: None,
        },
        GroupFilterTestCase {
            description: "a whole job picked runs that job alone",
            select: &["job:job_b"],
            exclude: &[],
            expected_members: Some(&[("job_b", &["inventory"])]),
            expected_refusal: None,
        },
        GroupFilterTestCase {
            description: "an exclusion leaves the other jobs whole",
            select: &[],
            exclude: &["job:job_a"],
            expected_members: Some(&[
                ("job_b", &["inventory"]),
                ("job_c", &["customer_notes", "customers"]),
                ("job_d", &["product_prices", "products"]),
            ]),
            expected_refusal: None,
        },
        GroupFilterTestCase {
            description: "a filter matching no node of the group is refused",
            select: &["refunds"],
            exclude: &[],
            expected_members: None,
            expected_refusal: Some("the selectors leave none of the group's nodes"),
        },
    ];
    for backend in [Backend::Sqlite, Backend::Postgres] {
        run(async {
            let Some(fixture) = open_test_store(backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_filter_group(store, location, json!({})).await;
            for test_case in &test_cases {
                let run_id = Uuid::now_v7();
                let outcome = request_filtered_group(
                    store,
                    (location, run_id),
                    (test_case.select, test_case.exclude),
                )
                .await;
                assert_eq!(
                    outcome.as_ref().err().map(ToString::to_string),
                    test_case
                        .expected_refusal
                        .map(|reason| format!("invalid control-plane data: {reason}")),
                    "{backend:?}: {}",
                    test_case.description
                );
                let Some(expected) = test_case.expected_members else {
                    continue;
                };
                let expected: BTreeMap<String, BTreeSet<String>> = expected
                    .iter()
                    .map(|(job, nodes)| {
                        (
                            (*job).to_owned(),
                            nodes.iter().map(|node| (*node).to_owned()).collect(),
                        )
                    })
                    .collect();
                assert_eq!(
                    member_selections(store, run_id).await,
                    expected,
                    "{backend:?}: {}: the members the run holds and the nodes each runs",
                    test_case.description
                );
                let frozen = stored_request(store, run_id).await;
                assert_eq!(
                    (
                        frozen.kind,
                        frozen.job_key.as_deref(),
                        frozen.selection,
                        frozen.narrowing,
                        frozen.rerun_of_run_id,
                    ),
                    (
                        RunKind::JobGroup,
                        Some("filter_job_group"),
                        expected.into_values().flatten().collect(),
                        Some(RunNarrowing {
                            select: test_case.select.iter().map(|s| (*s).to_owned()).collect(),
                            exclude: test_case.exclude.iter().map(|s| (*s).to_owned()).collect(),
                        }),
                        None,
                    ),
                    "{backend:?}: {}: one run of the group, holding only what its members run, with its filter",
                    test_case.description
                );
            }
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_filter_that_leaves_out_a_middle_job_when_the_group_runs_then_the_last_job_still_waits_for_the_first()
 {
    let test_cases = [
        GroupFilterOrderTestCase {
            description: "SQLite: job_c waits for job_a through job_b, which isn't in the run, and job_d starts at once",
            backend: Backend::Sqlite,
            select: &["orders", "customers", "products"],
            expected_rounds: &[&["job_a", "job_d"], &["job_c"]],
            expected_status: RunStatus::Success,
        },
        GroupFilterOrderTestCase {
            description: "PostgreSQL: job_c waits for job_a through job_b, which isn't in the run, and job_d starts at once",
            backend: Backend::Postgres,
            select: &["orders", "customers", "products"],
            expected_rounds: &[&["job_a", "job_d"], &["job_c"]],
            expected_status: RunStatus::Success,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_filter_group(store, location, json!({})).await;
            let run_id = Uuid::now_v7();
            request_filtered_group(store, (location, run_id), (test_case.select, &[]))
                .await
                .expect("request the filtered group");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let rounds = run_group_rounds(store, (&lease, location), &BTreeMap::new()).await;
            assert_eq!(
                rounds, test_case.expected_rounds,
                "{}",
                test_case.description
            );
            let runs = list_runs(store, (location, "development"), 100)
                .await
                .expect("runs")
                .runs;
            assert_eq!(
                runs.iter()
                    .find(|record| record.run_id == run_id)
                    .map(|record| record.status),
                Some(test_case.expected_status),
                "{}: the job left out neither runs nor holds the outcome back",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_group_run_that_failed_at_a_middle_job_when_its_failures_rerun_then_one_new_run_of_the_group_runs_only_what_was_left_in_job_order()
 {
    let test_cases = [
        GroupFailuresRerunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_failed_rounds: &[&["job_a", "job_d"], &["job_b"]],
            expected_members: &[
                ("job_b", &["inventory"]),
                ("job_c", &["customer_notes", "customers"]),
            ],
            expected_rerun_rounds: &[&["job_b"], &["job_c"]],
            expected_statuses: (RunStatus::Failed, RunStatus::Success),
        },
        GroupFailuresRerunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_failed_rounds: &[&["job_a", "job_d"], &["job_b"]],
            expected_members: &[
                ("job_b", &["inventory"]),
                ("job_c", &["customer_notes", "customers"]),
            ],
            expected_rerun_rounds: &[&["job_b"], &["job_c"]],
            expected_statuses: (RunStatus::Failed, RunStatus::Success),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_filter_group(store, location, json!({})).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let failed = Uuid::now_v7();
            request_filtered_group(store, (location, failed), (&[], &[]))
                .await
                .expect("request the whole group");
            let rounds = run_group_rounds(
                store,
                (&lease, location),
                &BTreeMap::from([("job_b", (NodeOutcome::Failed, RunOutcome::Failed))]),
            )
            .await;
            assert_eq!(
                rounds, test_case.expected_failed_rounds,
                "{}: job_c is skipped once job_b fails",
                test_case.description
            );
            let rerun = Uuid::now_v7();
            request_filtered_group(
                store,
                (location, rerun),
                (&[format!("failed:{failed}+,run:{failed}").as_str()], &[]),
            )
            .await
            .expect("rerun what didn't succeed");
            let expected: BTreeMap<String, BTreeSet<String>> = test_case
                .expected_members
                .iter()
                .map(|(job, nodes)| {
                    (
                        (*job).to_owned(),
                        nodes.iter().map(|node| (*node).to_owned()).collect(),
                    )
                })
                .collect();
            assert_eq!(
                member_selections(store, rerun).await,
                expected,
                "{}: only job_b's failed node and job_c's nodes run again",
                test_case.description
            );
            let frozen = stored_request(store, rerun).await;
            assert_eq!(
                (
                    frozen.kind,
                    frozen.origin,
                    frozen.rerun_of_run_id,
                    frozen.chain_run_id
                ),
                (
                    RunKind::JobGroup,
                    RunOrigin::Rerun,
                    Some(failed),
                    Some(failed)
                ),
                "{}: a new run of the group, linked as a rerun of the one that failed",
                test_case.description
            );
            let rounds = run_group_rounds(store, (&lease, location), &BTreeMap::new()).await;
            assert_eq!(
                rounds, test_case.expected_rerun_rounds,
                "{}: job_c runs after job_b",
                test_case.description
            );
            let runs = list_runs(store, (location, "development"), 100)
                .await
                .expect("runs")
                .runs;
            let status = |run_id: Uuid| {
                runs.iter()
                    .find(|record| record.run_id == run_id)
                    .map(|record| record.status)
            };
            assert_eq!(
                (status(failed), status(rerun)),
                (
                    Some(test_case.expected_statuses.0),
                    Some(test_case.expected_statuses.1)
                ),
                "{}: the rerun succeeds and the run it reran keeps its outcome",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_filter_naming_a_past_group_run_when_the_group_runs_then_it_is_linked_as_a_rerun_only_of_an_ended_run_holding_all_its_nodes()
 {
    let test_cases = [
        GroupRerunLinkTestCase {
            description: "SQLite: an ended run, filtered to its own nodes, is rerun",
            backend: Backend::Sqlite,
            source_select: &["orders", "customers"],
            source_ended: true,
            also_select: &[],
            expected_link: (RunOrigin::Rerun, true),
        },
        GroupRerunLinkTestCase {
            description: "SQLite: a run still under way is not rerun, so the new run waits for it",
            backend: Backend::Sqlite,
            source_select: &["orders", "customers"],
            source_ended: false,
            also_select: &[],
            expected_link: (RunOrigin::Manual, false),
        },
        GroupRerunLinkTestCase {
            description: "SQLite: a filter reaching beyond the ended run's nodes is no rerun of it",
            backend: Backend::Sqlite,
            source_select: &["orders", "customers"],
            source_ended: true,
            also_select: &["products"],
            expected_link: (RunOrigin::Manual, false),
        },
        GroupRerunLinkTestCase {
            description: "PostgreSQL: a run still under way is not rerun, so the new run waits for it",
            backend: Backend::Postgres,
            source_select: &["orders", "customers"],
            source_ended: false,
            also_select: &[],
            expected_link: (RunOrigin::Manual, false),
        },
        GroupRerunLinkTestCase {
            description: "PostgreSQL: a filter reaching beyond the ended run's nodes is no rerun of it",
            backend: Backend::Postgres,
            source_select: &["orders", "customers"],
            source_ended: true,
            also_select: &["products"],
            expected_link: (RunOrigin::Manual, false),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_filter_group(store, location, json!({})).await;
            let source = Uuid::now_v7();
            request_filtered_group(store, (location, source), (test_case.source_select, &[]))
                .await
                .expect("request the source run");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let no_failures = BTreeMap::new();
            let rounds: Vec<Vec<String>> = OptionFuture::from(
                test_case
                    .source_ended
                    .then(|| run_group_rounds(store, (&lease, location), &no_failures)),
            )
            .await
            .unwrap_or_default();
            assert_eq!(
                rounds.is_empty(),
                !test_case.source_ended,
                "{}: the source run ran only when it should end",
                test_case.description
            );
            let named = format!("run:{source}");
            let select: Vec<&str> = [named.as_str()]
                .into_iter()
                .chain(test_case.also_select.iter().copied())
                .collect();
            let rerun = Uuid::now_v7();
            request_filtered_group(store, (location, rerun), (&select, &[]))
                .await
                .expect("request the new run");
            let frozen = stored_request(store, rerun).await;
            assert_eq!(
                (frozen.origin, frozen.rerun_of_run_id),
                (
                    test_case.expected_link.0,
                    test_case.expected_link.1.then_some(source)
                ),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_run_that_failed_only_a_singular_audit_when_the_group_reruns_what_didnt_succeed_then_the_audit_runs_alone_in_the_member_that_ran_it()
 {
    const GROUP_FAILURES: &str = "failed:{failed}+,run:{failed}";
    const RAN_BY_JOB_C: &[(&str, &[&str])] = &[("job_c", &[RECONCILE_AUDIT])];
    const RAN_BY_JOB_D: &[(&str, &[&str])] = &[("job_d", &[RECONCILE_AUDIT])];
    const UNRECORDED: &str = "run {failed} records no member of filter_job_group that ran audit:customers_match_products, so a rerun of filter_job_group can't run it; rerun it on its own with 'Rerun the failed audit only', or leave it out with --exclude audit:customers_match_products";
    let test_cases = [
        GroupAuditRerunTestCase {
            description: "SQLite: the audit reads job_c's and job_d's models and runs in job_c, which ran it",
            backend: Backend::Sqlite,
            source: (FILTER_GROUP, "job_c"),
            failed_audit: (NodeOutcome::Success, None),
            rerun_select: GROUP_FAILURES,
            expected_members: Some(RAN_BY_JOB_C),
            expected_refusal: None,
        },
        GroupAuditRerunTestCase {
            description: "PostgreSQL: the audit reads job_c's and job_d's models and runs in job_c, which ran it",
            backend: Backend::Postgres,
            source: (FILTER_GROUP, "job_c"),
            failed_audit: (NodeOutcome::Success, None),
            rerun_select: GROUP_FAILURES,
            expected_members: Some(RAN_BY_JOB_C),
            expected_refusal: None,
        },
        GroupAuditRerunTestCase {
            description: "SQLite: the same audit runs in job_d when the run records job_d ran it",
            backend: Backend::Sqlite,
            source: (FILTER_GROUP, "job_d"),
            failed_audit: (NodeOutcome::Success, None),
            rerun_select: GROUP_FAILURES,
            expected_members: Some(RAN_BY_JOB_D),
            expected_refusal: None,
        },
        GroupAuditRerunTestCase {
            description: "SQLite: a job's own run records no member of the group, so the group can't place its audit",
            backend: Backend::Sqlite,
            source: ("job_c", "job_c"),
            failed_audit: (NodeOutcome::Success, None),
            rerun_select: "failed:{failed}",
            expected_members: None,
            expected_refusal: Some(UNRECORDED),
        },
        GroupAuditRerunTestCase {
            description: "SQLite: an audit that failed attached to customers reruns with customers, which a typed failed: filter selects",
            backend: Backend::Sqlite,
            source: (FILTER_GROUP, "job_c"),
            failed_audit: (NodeOutcome::Failed, Some("customers")),
            rerun_select: "failed:{failed}",
            expected_members: Some(&[("job_c", &["customer_notes", "customers"])]),
            expected_refusal: None,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_audited_filter_group(store, location, 1).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let (job_key, ran_it) = test_case.source;
            let failed = Uuid::now_v7();
            request_filtered_job(store, (location, failed), job_key, (&[], &[]))
                .await
                .expect("request the source run");
            run_group_rounds_failing_audits(
                store,
                (&lease, location),
                (
                    &BTreeMap::from([(ran_it, (test_case.failed_audit.0, RunOutcome::Failed))]),
                    &BTreeMap::from([(
                        ran_it,
                        ("customers_match_products", test_case.failed_audit.1),
                    )]),
                ),
            )
            .await;
            let with_failed = |text: &str| text.replace("{failed}", &failed.to_string());
            let selector = with_failed(test_case.rerun_select);
            let rerun = Uuid::now_v7();
            let outcome =
                request_filtered_group(store, (location, rerun), (&[selector.as_str()], &[])).await;
            assert_eq!(
                outcome.as_ref().err().map(ToString::to_string),
                test_case
                    .expected_refusal
                    .map(|reason| format!("invalid control-plane data: {}", with_failed(reason))),
                "{}",
                test_case.description
            );
            let Some(expected) = test_case.expected_members else {
                close_test_store(fixture).await;
                return;
            };
            let expected: BTreeMap<String, BTreeSet<String>> = expected
                .iter()
                .map(|(job, keys)| {
                    (
                        (*job).to_owned(),
                        keys.iter().map(|key| (*key).to_owned()).collect(),
                    )
                })
                .collect();
            assert_eq!(
                member_selections(store, rerun).await,
                expected,
                "{}: the audit alone, in the member that ran it; no model is built again",
                test_case.description
            );
            let frozen = stored_request(store, rerun).await;
            let (_, None) = test_case.failed_audit else {
                assert_eq!(
                    frozen.member_audits,
                    BTreeMap::new(),
                    "{}: an attached audit is no member audit; it reruns with its node",
                    test_case.description
                );
                close_test_store(fixture).await;
                return;
            };
            assert_eq!(
                (
                    frozen.selection,
                    frozen.member_audits,
                    frozen.origin,
                    frozen.rerun_of_run_id
                ),
                (
                    BTreeSet::new(),
                    BTreeMap::from([(
                        RECONCILE_AUDIT.to_owned(),
                        BTreeSet::from([ran_it.to_owned()])
                    )]),
                    RunOrigin::Rerun,
                    Some(failed)
                ),
                "{}: the group's own nodes stay nodes only, and it reruns the run that failed",
                test_case.description
            );
            let newest = publish_audited_filter_group(store, location, 2).await;
            let started = claim_started(store, (&lease, location)).await;
            assert_eq!(
                (started.job_key, started.selection, started.snapshot_id),
                (
                    Some(ran_it.to_owned()),
                    BTreeSet::from([RECONCILE_AUDIT.to_owned()]),
                    newest
                ),
                "{}: a newer version that still publishes the audit serves the member, which keeps it",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_member_rerunning_a_failed_audit_alone_when_a_job_it_waits_for_fails_then_it_is_skipped_and_the_group_ends()
 {
    let test_cases = [
        GroupAuditSkipTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_rounds: &[&["job_a", "job_d"], &["job_b"]],
            expected_status: RunStatus::Failed,
            expected_from_failure: (true, 0),
        },
        GroupAuditSkipTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_rounds: &[&["job_a", "job_d"], &["job_b"]],
            expected_status: RunStatus::Failed,
            expected_from_failure: (true, 0),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            publish_audited_filter_group(store, location, 1).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let failed = Uuid::now_v7();
            request_filtered_group(store, (location, failed), (&[], &[]))
                .await
                .expect("request the whole group");
            run_group_rounds_failing_audits(
                store,
                (&lease, location),
                (
                    &BTreeMap::from([("job_c", (NodeOutcome::Success, RunOutcome::Failed))]),
                    &BTreeMap::from([("job_c", ("customers_match_products", None))]),
                ),
            )
            .await;
            let rerun = Uuid::now_v7();
            request_filtered_group(
                store,
                (location, rerun),
                (&[format!("run:{failed}").as_str()], &[]),
            )
            .await
            .expect("rerun the whole run, its failed audit included");
            let rounds = run_group_rounds(
                store,
                (&lease, location),
                &BTreeMap::from([("job_b", (NodeOutcome::Failed, RunOutcome::Failed))]),
            )
            .await;
            let runs = list_runs(store, (location, "development"), 100)
                .await
                .expect("runs")
                .runs;
            let status = runs
                .iter()
                .find(|record| record.run_id == rerun)
                .map(|record| record.status);
            assert_eq!(
                (rounds, status),
                (
                    test_case
                        .expected_rounds
                        .iter()
                        .map(|round| round.iter().map(|job| (*job).to_owned()).collect())
                        .collect::<Vec<Vec<String>>>(),
                    Some(test_case.expected_status)
                ),
                "{}: job_c, which waits for job_b and was to rerun the audit, is skipped, and the group still ends",
                test_case.description
            );
            let from_failure = Uuid::now_v7();
            request_rerun(
                store,
                (
                    &AuditContext {
                        actor: "test-operator".into(),
                        granting_role: "control-store-owner".into(),
                        request_id: Uuid::now_v7(),
                        ip_address: None,
                    },
                    None,
                ),
                &RerunRequest {
                    run_id: from_failure,
                    source_run_id: rerun,
                    from_failure: true,
                    reason: "Rerun what failed".into(),
                    priority: 0,
                    nodes: Vec::new(),
                },
            )
            .await
            .expect("rerun the group from failure");
            let frozen = stored_request(store, from_failure).await;
            assert_eq!(
                (
                    frozen.selection.contains("inventory"),
                    frozen.member_audits.len()
                ),
                test_case.expected_from_failure,
                "{}: a rerun from failure reruns the failed nodes only, not the audit the group run held for job_c",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
