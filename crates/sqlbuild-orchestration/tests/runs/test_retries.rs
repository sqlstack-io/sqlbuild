//! A job's `on_failure` policy reruns failed work from failure until its retries are spent or a person cancels.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::credentials::models::{AuditContext, DefaultRole};
use crate::credentials::tests::location_helpers::create_location;
use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::main::{
    execution::change_run::change_run, execution::claim_next_run::claim_next_run,
    listings::list_runs::list_runs, requests::request_job_run::request_job_run,
    requests::request_rerun::request_rerun,
};
use crate::runs::models::{
    JobRunRequest, NodeOutcome, QueueWait, RerunRequest, RunAuthority, RunChange, RunChangeRequest,
    RunClaim, RunOrigin, RunOutcome, RunStatus,
};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::rows;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::test_types::{MidRunRetryTestCase, RetryChainTestCase};
use crate::runs::types::RunsListing;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::{begin::begin, commit::commit, migrate_store::migrate_store};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;
use crate::warehouse_history::main::runs::read_person_run_events::read_person_run_events;

#[test]
fn given_a_job_with_on_failure_when_its_runs_fail_then_retries_rerun_failed_work_until_spent_or_cancelled()
 {
    let test_cases = [
        RetryChainTestCase {
            description: "SQLite retry chain",
            backend: Backend::Sqlite,
            expected_attempts: vec![1, 2],
            expected_delayed_attempt: 1,
        },
        RetryChainTestCase {
            description: "PostgreSQL retry chain",
            backend: Backend::Postgres,
            expected_attempts: vec![1, 2],
            expected_delayed_attempt: 1,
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
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({
                    "orders": {"description": "Build orders", "selection": ["orders", "customers"],
                        "on_failure": {"retries": 2, "retry_delay_seconds": 0}},
                    "inventory": {"description": "Build inventory", "selection": ["inventory"],
                        "on_failure": {"retries": 3, "retry_delay_seconds": 3600}}
                }),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            let requested = |job_key: &str| JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: job_key.into(),
                reason: "Build".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            let source = requested("orders");
            request_job_run(store, (&context, None), &source)
                .await
                .expect("request orders");
            let first = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("source run");
            finish(store, &first, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            let retry_one = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim first retry")
                .expect("first retry");
            finish(store, &retry_one, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            let retry_two = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim second retry")
                .expect("second retry");
            finish(store, &retry_two, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            assert!(
                claim_next_run(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim after retries are spent")
                    .is_none(),
                "{}: no retry is queued once retries are spent",
                test_case.description
            );
            assert_eq!(
                [&retry_one, &retry_two]
                    .map(|claim| (claim.request.origin, claim.request.rerun_of_run_id)),
                [
                    (RunOrigin::Rerun, Some(source.run_id)),
                    (RunOrigin::Rerun, Some(retry_one.request.run_id)),
                ],
                "{}: each retry reruns the run before it",
                test_case.description
            );
            assert_eq!(
                [&retry_one, &retry_two].map(|claim| claim.request.chain_run_id),
                [Some(source.run_id), Some(source.run_id)],
                "{}: every retry keeps the first run of the chain as its root",
                test_case.description
            );
            assert_eq!(
                [&retry_one, &retry_two]
                    .map(|claim| claim.request.retry.as_ref().map(|retry| retry.attempt))
                    .to_vec(),
                test_case
                    .expected_attempts
                    .iter()
                    .copied()
                    .map(Some)
                    .collect::<Vec<_>>(),
                "{}",
                test_case.description
            );

            let delayed = requested("inventory");
            request_job_run(store, (&context, None), &delayed)
                .await
                .expect("request inventory");
            let claim = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("inventory run");
            finish(store, &claim, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            assert!(
                claim_next_run(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim before the delay")
                    .is_none(),
                "a retry is not claimed before its delay"
            );
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, queued) = list_runs_in(transaction, scope, RunsListing::Queue(20))
                .await
                .expect("queue");
            commit(transaction).await.expect("commit");
            let [waiting] = queued.as_slice() else {
                panic!("one waiting retry, not {queued:?}");
            };
            let waits = &waiting.queue.as_ref().expect("queue state").waits;
            assert!(
                matches!(waits.as_slice(), [QueueWait::RetryDelay { attempt, .. }] if *attempt == test_case.expected_delayed_attempt),
                "{}: {waits:?}",
                test_case.description
            );
            change_run(
                store,
                RunAuthority::Operator(&context),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: waiting.run_id,
                    claim_id: None,
                    change: RunChange::CancelRequested {
                        actor: "test-operator".into(),
                        reason: "stop retrying".into(),
                    },
                },
            )
            .await
            .expect("cancel the pending retry");
            let runs = list_runs(store, scope, 20).await.expect("list");
            let inventory: Vec<RunStatus> = runs
                .iter()
                .filter(|run| run.job_key.as_deref() == Some("inventory"))
                .map(|run| run.status)
                .collect();
            assert_eq!(
                inventory,
                vec![RunStatus::Cancelled, RunStatus::Failed],
                "{}: cancelling the pending retry ends the chain",
                test_case.description
            );
            let rerun = RerunRequest {
                run_id: Uuid::now_v7(),
                source_run_id: waiting.run_id,
                from_failure: false,
                reason: "Retry by hand".into(),
                priority: 0,
                nodes: Vec::new(),
            };
            request_rerun(store, (&context, None), &rerun)
                .await
                .expect("rerun the cancelled retry");
            assert_eq!(
                claim_next_run(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim the rerun")
                    .map(|claim| claim.request.run_id),
                Some(rerun.run_id),
                "{}: a person's rerun of a retry starts at once, without the retry's delay",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

/// The worker of `claim` reports `change`.
async fn report(store: &ControlStore, claim: &RunClaim, change: RunChange) {
    change_run(
        store,
        RunAuthority::Worker {
            run_id: claim.request.run_id,
            claim_id: claim.claim_id,
        },
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: claim.request.run_id,
            claim_id: Some(claim.claim_id),
            change,
        },
    )
    .await
    .expect("worker fact");
}

fn node_finished(node_key: &str, outcome: NodeOutcome) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome,
        rows_affected: Some(1),
        table_rows: None,
        no_change_reason: None,
        error_code: None,
        skipped_because_of: None,
        error_message: None,
        phase: None,
    }
}

/// The automatic retries of `source_run_id`: their status and selection, oldest first.
async fn retries_of(store: &ControlStore, source_run_id: Uuid) -> Vec<(String, Vec<String>)> {
    rows(
        store,
        "SELECT status, selection_json FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by='system:retry' ORDER BY queued_at, run_id",
        vec![Parameter::Id(source_run_id)],
    )
    .await
    .iter()
    .map(|row| {
        let selection = crate::runs::tests::helpers::json_column(&row["selection_json"]);
        (
            row["status"].as_str().unwrap_or_default().to_owned(),
            serde_json::from_value(selection).expect("selection"),
        )
    })
    .collect()
}

/// The messages of the events recorded on `run_id`, oldest first, as a person reads them.
async fn messages_of(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    (location, run_id): (Uuid, Uuid),
) -> Vec<String> {
    read_person_run_events(
        store,
        (context, admin),
        ((location, "development", run_id), (0, 1000, &[])),
        DefaultRole::None,
    )
    .await
    .expect("events")
    .expect("run")
    .into_iter()
    .filter_map(|event| event.message)
    .collect()
}

#[test]
fn given_a_node_fails_while_its_run_goes_on_when_the_job_retries_then_the_retry_is_queued_at_once_and_a_rerun_takes_over_its_nodes()
 {
    let test_cases = [
        MidRunRetryTestCase {
            description: "SQLite mid-run retry",
            backend: Backend::Sqlite,
        },
        MidRunRetryTestCase {
            description: "PostgreSQL mid-run retry",
            backend: Backend::Postgres,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let description = test_case.description;
            migrate_store(store).await.expect("migrate");
            let location = create_location(store, "orders", "test-admin")
                .await
                .expect("location");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("administrator");
            let mut input = snapshot(location);
            input.documents.insert(
                "jobs".into(),
                json!({
                    "orders": {"description": "Build orders", "selection": ["orders", "customers"],
                        "on_failure": {"retries": 1, "retry_delay_seconds": 0}},
                    "inventory": {"description": "Build inventory", "selection": ["inventory", "products"],
                        "on_failure": {"retries": 2, "retry_delay_seconds": 3600}},
                    "customers": {"description": "Build customers", "selection": ["orders", "customers"],
                        "on_failure": {"retries": 1, "retry_delay_seconds": 3600}}
                }),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let scope = (location, "development");
            let requested = |job_key: &str| JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: job_key.into(),
                reason: "Build".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };

            let source = requested("orders");
            request_job_run(store, (&context, None), &source)
                .await
                .expect("request orders");
            let first = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("source run");
            report(store, &first, RunChange::Started).await;
            report(store, &first, node_finished("orders", NodeOutcome::Failed)).await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                vec![("queued".to_owned(), vec!["orders".to_owned()])],
                "{description}: the failed node's retry is queued while customers still builds"
            );
            assert!(
                messages_of(store, (&context, admin), (location, source.run_id))
                    .await
                    .contains(&"orders failed, retrying now (attempt 2 of 2)".to_owned()),
                "{description}: the source run's log says its failure will be retried"
            );
            report(
                store,
                &first,
                node_finished("customers", NodeOutcome::Success),
            )
            .await;
            report(
                store,
                &first,
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "orders failed".into(),
                    exit_code: Some(1),
                },
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                vec![("queued".to_owned(), vec!["orders".to_owned()])],
                "{description}: the run's end adds no second retry for a node already retried"
            );
            let retry = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim the retry")
                .expect("retry");
            assert_eq!(
                (
                    retry.request.origin,
                    retry.request.rerun_of_run_id,
                    retry.request.retry.as_ref().map(|retry| retry.attempt),
                ),
                (RunOrigin::Rerun, Some(source.run_id), Some(1)),
                "{description}: the retry reruns the source as its first attempt"
            );
            finish(store, &retry, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            assert!(
                claim_next_run(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim after the retry")
                    .is_none(),
                "{description}: orders used its one retry"
            );

            let cancelled = requested("customers");
            request_job_run(store, (&context, None), &cancelled)
                .await
                .expect("request customers");
            let running = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("customers run");
            report(store, &running, RunChange::Started).await;
            report(
                store,
                &running,
                node_finished("orders", NodeOutcome::Failed),
            )
            .await;
            change_run(
                store,
                RunAuthority::Operator(&context),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: cancelled.run_id,
                    claim_id: None,
                    change: RunChange::CancelRequested {
                        actor: "test-operator".into(),
                        reason: "stop".into(),
                    },
                },
            )
            .await
            .expect("cancel the running run");
            assert_eq!(
                retries_of(store, cancelled.run_id).await,
                vec![("cancelled".to_owned(), vec!["orders".to_owned()])],
                "{description}: cancelling a run cancels the retry its failure queued while it ran"
            );
            report(
                store,
                &running,
                RunChange::Finished {
                    outcome: RunOutcome::Cancelled,
                    reason: "cancelled".into(),
                    exit_code: None,
                },
            )
            .await;

            let delayed = requested("inventory");
            request_job_run(store, (&context, None), &delayed)
                .await
                .expect("request inventory");
            let claim = claim_next_run(store, &lease, &limits, Some(scope))
                .await
                .expect("claim")
                .expect("inventory run");
            finish(store, &claim, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            assert_eq!(
                retries_of(store, delayed.run_id).await,
                vec![(
                    "queued".to_owned(),
                    vec!["inventory".to_owned(), "products".to_owned()]
                )],
                "{description}: one delayed retry covers both failed nodes"
            );
            let rerun = |nodes: &[&str]| RerunRequest {
                run_id: Uuid::now_v7(),
                source_run_id: delayed.run_id,
                from_failure: false,
                reason: "Rerun by hand".into(),
                priority: 0,
                nodes: nodes.iter().map(|node| (*node).into()).collect(),
            };
            let takeover = rerun(&["inventory"]);
            request_rerun(store, (&context, None), &takeover)
                .await
                .expect("rerun inventory");
            assert_eq!(
                retries_of(store, delayed.run_id).await,
                vec![("queued".to_owned(), vec!["products".to_owned()])],
                "{description}: the rerun takes inventory over from the queued retry"
            );
            let retry_id: Uuid = serde_json::from_value(
                rows(
                    store,
                    "SELECT run_id FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by='system:retry'",
                    vec![Parameter::Id(delayed.run_id)],
                )
                .await[0]["run_id"]
                    .clone(),
            )
            .expect("retry id");
            assert!(
                messages_of(store, (&context, admin), (location, retry_id))
                    .await
                    .contains(&format!(
                        "Rerun {} builds inventory instead",
                        takeover.run_id
                    )),
                "{description}: the retry's log names the rerun that took a node over"
            );
            request_rerun(store, (&context, None), &rerun(&["products"]))
                .await
                .expect("rerun products");
            assert_eq!(
                retries_of(store, delayed.run_id).await,
                vec![("cancelled".to_owned(), vec!["products".to_owned()])],
                "{description}: a retry left with no nodes is cancelled"
            );
            close_test_store(fixture).await;
        });
    }
}
