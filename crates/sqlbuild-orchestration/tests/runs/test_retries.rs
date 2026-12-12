//! A job's `on_failure` policy reruns failed work from failure until its retries are spent or a person cancels.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::people::bootstrap_user::bootstrap_user;
use crate::credentials::models::AuditContext;
use crate::credentials::tests::location_helpers::create_location;
use crate::runs::_helpers::lifecycle::reads::list_runs_in;
use crate::runs::main::{
    execution::advance_groups::advance_groups, execution::change_run::change_run,
    execution::change_run_batch::change_run_batch,
    execution::claim_next_run::claim_next_run, listings::list_runs::list_runs,
    requests::request_job_run::request_job_run, requests::request_rerun::request_rerun,
};
use crate::runs::models::RunListing;
use crate::runs::models::{
    JobRunRequest, NodeOutcome, QueueWait, RerunRequest, RunAuthority, RunChange, RunChangeRequest,
    RunOrigin, RunOutcome, RunStatus,
};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::helpers::rows;
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::retry_helpers::{
    HeldNodes, apply_node_changes, messages_of, node_changes, node_finished, report, retries_of,
};
use crate::runs::tests::test_types::{
    BatchBoundaryTestCase, MidRunRetryTestCase, RetryBoundaryTestCase, RetryChainTestCase,
};
use crate::runs::types::RunsListing;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotNode;
use crate::store::main::{
    begin::begin, commit::commit, migrate_store::migrate_store, query::query,
};
use crate::store::models::{Parameter, TransactionMode};
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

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
            let (transaction, RunListing { runs: queued, .. }) =
                list_runs_in(transaction, scope, RunsListing::Queue(20))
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
            let runs = list_runs(store, scope, 20).await.expect("list").runs;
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

#[test]
fn given_a_node_fails_while_its_run_goes_on_when_the_job_retries_then_the_retry_is_queued_at_once_and_a_rerun_takes_over_its_nodes()
 {
    let test_cases = [
        MidRunRetryTestCase {
            description: "SQLite mid-run retry",
            backend: Backend::Sqlite,
            expected_retry_message: "orders failed, retrying now (attempt 2 of 2)",
        },
        MidRunRetryTestCase {
            description: "PostgreSQL mid-run retry",
            backend: Backend::Postgres,
            expected_retry_message: "orders failed, retrying now (attempt 2 of 2)",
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
                "{}: the failed node's retry is queued while customers still builds",
                test_case.description
            );
            assert!(
                messages_of(store, (&context, admin), (location, source.run_id))
                    .await
                    .contains(&test_case.expected_retry_message.to_owned()),
                "{}: the source run's log says its failure will be retried",
                test_case.description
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
                    reason_code: None,
                    exit_code: Some(1),
                },
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                vec![("queued".to_owned(), vec!["orders".to_owned()])],
                "{}: the run's end adds no second retry for a node already retried",
                test_case.description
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
                "{}: the retry reruns the source as its first attempt",
                test_case.description
            );
            finish(store, &retry, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            assert!(
                claim_next_run(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim after the retry")
                    .is_none(),
                "{}: orders used its one retry",
                test_case.description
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
                "{}: cancelling a run cancels the retry its failure queued while it ran",
                test_case.description
            );
            report(
                store,
                &running,
                RunChange::Finished {
                    outcome: RunOutcome::Cancelled,
                    reason: "cancelled".into(),
                    reason_code: None,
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
                "{}: one delayed retry covers both failed nodes",
                test_case.description
            );
            let rerun = |nodes: &[&str]| RerunRequest {
                run_id: Uuid::now_v7(),
                source_run_id: delayed.run_id,
                from_failure: false,
                reason: "Rerun by hand".into(),
                priority: 0,
                nodes: nodes.iter().map(|node| (*node).into()).collect(),
            };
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
            let mut held = HeldNodes::new();
            let first_read = node_changes(store, retry_id, None).await;
            apply_node_changes(&mut held, &first_read);
            let takeover = rerun(&["inventory"]);
            request_rerun(store, (&context, None), &takeover)
                .await
                .expect("rerun inventory");
            assert_eq!(
                retries_of(store, delayed.run_id).await,
                vec![("queued".to_owned(), vec!["products".to_owned()])],
                "{}: the rerun takes inventory over from the queued retry",
                test_case.description
            );
            let narrowed = node_changes(store, retry_id, Some(first_read.version)).await;
            assert!(
                narrowed.version > first_read.version && narrowed.runs.iter().all(|run| run.whole),
                "{}: narrowing the retry moves its version and sends its nodes whole: {narrowed:?}",
                test_case.description
            );
            assert_eq!(
                rows(
                    store,
                    "SELECT last_event_storage_id FROM sqb_runs WHERE run_id=$1",
                    vec![Parameter::Id(retry_id)],
                )
                .await[0]["last_event_storage_id"]
                    .as_i64(),
                Some(narrowed.version),
                "{}: the retry's listed event moves with its node set, so a page holding it reads again",
                test_case.description
            );
            apply_node_changes(&mut held, &narrowed);
            let mut full = HeldNodes::new();
            apply_node_changes(&mut full, &node_changes(store, retry_id, None).await);
            assert_eq!(
                (
                    held.clone(),
                    held[&retry_id].keys().cloned().collect::<Vec<_>>()
                ),
                (full, vec!["products".to_owned()]),
                "{}: the page that held the retry before it was narrowed no longer holds inventory",
                test_case.description
            );
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET node_set_storage_id=NULL WHERE run_id=$1",
                vec![Parameter::Id(retry_id)],
            )
            .await
            .expect("forget the node set's version");
            commit(transaction).await.expect("commit");
            assert!(
                node_changes(store, retry_id, Some(narrowed.version))
                    .await
                    .full,
                "{}: a run whose node set predates its recording is read in full",
                test_case.description
            );
            assert!(
                messages_of(store, (&context, admin), (location, retry_id))
                    .await
                    .contains(&format!(
                        "Rerun {} builds inventory instead",
                        takeover.run_id
                    )),
                "{}: the retry's log names the rerun that took a node over",
                test_case.description
            );
            request_rerun(store, (&context, None), &rerun(&["products"]))
                .await
                .expect("rerun products");
            assert_eq!(
                retries_of(store, delayed.run_id).await,
                vec![("cancelled".to_owned(), vec!["products".to_owned()])],
                "{}: a retry left with no nodes is cancelled",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_claimed_retry_a_failed_input_or_a_group_retry_when_more_fails_or_a_person_reruns_then_no_retry_changes_under_a_worker_or_reads_unbuilt_input()
 {
    let test_cases = [
        RetryBoundaryTestCase {
            description: "SQLite retry boundaries",
            backend: Backend::Sqlite,
            expected_end_retry: &["customers", "inventory", "products"],
        },
        RetryBoundaryTestCase {
            description: "PostgreSQL retry boundaries",
            backend: Backend::Postgres,
            expected_end_retry: &["customers", "inventory", "products"],
        },
    ];
    for test_case in test_cases {
        // The store calls are boxed: this one future awaits five scenarios, and inline copies of their futures
        // outgrow a test thread's stack in a debug build.
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::new();
            let requested = |location: Uuid, job_key: &str| JobRunRequest {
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
            let rerun = |source_run_id: Uuid, nodes: &[&str]| RerunRequest {
                run_id: Uuid::now_v7(),
                source_run_id,
                from_failure: nodes.is_empty(),
                reason: "Rerun by hand".into(),
                priority: 0,
                nodes: nodes.iter().map(|node| (*node).into()).collect(),
            };

            // A retry a worker has claimed keeps the request the worker holds.
            let claimed_location = Box::pin(create_location(store, "orders", "test-admin"))
                .await
                .expect("location");
            let mut input = snapshot(claimed_location);
            input.documents.insert(
                "jobs".into(),
                json!({"orders": {"description": "Build orders", "selection": ["orders", "customers"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            Box::pin(publish_snapshot(store, &input))
                .await
                .expect("publish");
            let scope = (claimed_location, "development");
            let source = requested(claimed_location, "orders");
            Box::pin(request_job_run(store, (&context, None), &source))
                .await
                .expect("request orders");
            let first = Box::pin(claim_next_run(store, &lease, &limits, Some(scope)))
                .await
                .expect("claim")
                .expect("source run");
            report(store, &first, RunChange::Started).await;
            report(store, &first, node_finished("orders", NodeOutcome::Failed)).await;
            let retry = Box::pin(claim_next_run(store, &lease, &limits, Some(scope)))
                .await
                .expect("claim the retry")
                .expect("retry");
            report(
                store,
                &first,
                node_finished("customers", NodeOutcome::Failed),
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                vec![
                    ("queued".to_owned(), vec!["orders".to_owned()]),
                    ("queued".to_owned(), vec!["customers".to_owned()])
                ],
                "{}: a failure after the retry is claimed queues its own retry",
                test_case.description
            );
            report(
                store,
                &first,
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "orders and customers failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                },
            )
            .await;
            Box::pin(request_rerun(
                store,
                (&context, None),
                &rerun(source.run_id, &["orders"]),
            ))
            .await
            .expect("rerun orders");
            assert_eq!(
                (
                    retries_of(store, source.run_id).await,
                    rows(
                        store,
                        "SELECT cancel_requested_at FROM sqb_runs WHERE run_id=$1",
                        vec![Parameter::Id(retry.request.run_id)],
                    )
                    .await[0]["cancel_requested_at"]
                        .is_null()
                ),
                (
                    vec![
                        ("queued".to_owned(), vec!["orders".to_owned()]),
                        ("queued".to_owned(), vec!["customers".to_owned()])
                    ],
                    true
                ),
                "{}: a rerun leaves a claimed retry as its worker holds it",
                test_case.description
            );

            // A node whose input failed in the run waits for the run's end, which rebuilds the input too.
            let input_location = Box::pin(create_location(store, "inventory", "test-admin"))
                .await
                .expect("location");
            let mut input = snapshot(input_location);
            input
                .nodes
                .get_mut("inventory")
                .expect("inventory")
                .definition["deps"] = json!(["customers", "products"]);
            input.documents.insert(
                "jobs".into(),
                json!({"inventory": {"description": "Build inventory",
                    "selection": ["customers", "products", "inventory"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            Box::pin(publish_snapshot(store, &input))
                .await
                .expect("publish");
            let scope = (input_location, "development");
            let source = requested(input_location, "inventory");
            Box::pin(request_job_run(store, (&context, None), &source))
                .await
                .expect("request inventory");
            let claim = Box::pin(claim_next_run(store, &lease, &limits, Some(scope)))
                .await
                .expect("claim")
                .expect("inventory run");
            report(store, &claim, RunChange::Started).await;
            report(
                store,
                &claim,
                node_finished("products", NodeOutcome::Failed),
            )
            .await;
            report(
                store,
                &claim,
                node_finished("customers", NodeOutcome::Failed),
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                Vec::<(String, Vec<String>)>::new(),
                "{}: inventory reads products, which failed, so no retry starts mid-run",
                test_case.description
            );
            report(
                store,
                &claim,
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "products and customers failed".into(),
                    reason_code: None,
                    exit_code: Some(1),
                },
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                vec![(
                    "queued".to_owned(),
                    test_case
                        .expected_end_retry
                        .iter()
                        .map(|node| (*node).to_owned())
                        .collect::<Vec<_>>()
                )],
                "{}: the run's end retries the failed inputs with what reads them",
                test_case.description
            );

            // A source whose loader reads a node still running waits for the run's end too.
            let loader_location = Box::pin(create_location(store, "loads", "test-admin"))
                .await
                .expect("location");
            let mut input = snapshot(loader_location);
            input.nodes.insert(
                "loader:inventory_feed".into(),
                SnapshotNode {
                    kind: "loader".into(),
                    definition: json!({"name": "inventory_feed", "deps": ["customers", "products"]}),
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: Some("def inventory_feed(ctx): ...".into()),
                },
            );
            input.nodes.insert(
                "inventory".into(),
                SnapshotNode {
                    kind: "source".into(),
                    definition: json!({"name": "inventory", "entry": {"loader": "inventory_feed"},
                        "deps": ["loader:inventory_feed"]}),
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: None,
                },
            );
            input.documents.insert(
                "jobs".into(),
                json!({"inventory": {"description": "Load inventory",
                    "selection": ["customers", "products", "inventory"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            Box::pin(publish_snapshot(store, &input))
                .await
                .expect("publish");
            let scope = (loader_location, "development");
            let source = requested(loader_location, "inventory");
            Box::pin(request_job_run(store, (&context, None), &source))
                .await
                .expect("request inventory");
            let claim = Box::pin(claim_next_run(store, &lease, &limits, Some(scope)))
                .await
                .expect("claim")
                .expect("inventory run");
            report(store, &claim, RunChange::Started).await;
            report(
                store,
                &claim,
                node_finished("customers", NodeOutcome::Failed),
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                Vec::<(String, Vec<String>)>::new(),
                "{}: inventory's loader reads products, still to run, so no retry starts mid-run",
                test_case.description
            );

            // A source whose loader reads an intermediate loader waits for that loader's run too.
            let chain_location = Box::pin(create_location(store, "chained_loads", "test-admin"))
                .await
                .expect("location");
            let mut input = snapshot(chain_location);
            for (key, kind, definition) in [
                (
                    "loader:stage_feed",
                    "loader",
                    json!({"name": "stage_feed", "deps": ["products"]}),
                ),
                (
                    "source:stage_feed",
                    "source",
                    json!({"name": "stage_feed",
                    "entry": {"loader": "stage_feed"}, "intermediate_loader": true,
                    "deps": ["loader:stage_feed"]}),
                ),
                (
                    "loader:inventory_feed",
                    "loader",
                    json!({"name": "inventory_feed",
                    "deps": ["customers", "loader:stage_feed"]}),
                ),
                (
                    "inventory",
                    "source",
                    json!({"name": "inventory",
                    "entry": {"loader": "inventory_feed"}, "deps": ["loader:inventory_feed"]}),
                ),
            ] {
                input.nodes.insert(
                    key.into(),
                    SnapshotNode {
                        kind: kind.into(),
                        definition,
                        raw_sql: None,
                        compiled_sql: None,
                        python_source: None,
                    },
                );
            }
            input.documents.insert(
                "jobs".into(),
                json!({"inventory": {"description": "Load inventory through a staged feed",
                    "selection": ["customers", "products", "source:stage_feed", "inventory"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            Box::pin(publish_snapshot(store, &input))
                .await
                .expect("publish");
            let scope = (chain_location, "development");
            let source = requested(chain_location, "inventory");
            Box::pin(request_job_run(store, (&context, None), &source))
                .await
                .expect("request inventory");
            let claim = Box::pin(claim_next_run(store, &lease, &limits, Some(scope)))
                .await
                .expect("claim")
                .expect("inventory run");
            report(store, &claim, RunChange::Started).await;
            report(
                store,
                &claim,
                node_finished("products", NodeOutcome::Success),
            )
            .await;
            report(
                store,
                &claim,
                node_finished("customers", NodeOutcome::Failed),
            )
            .await;
            assert_eq!(
                retries_of(store, source.run_id).await,
                Vec::<(String, Vec<String>)>::new(),
                "{}: inventory's loader reads the staged feed, still to run, so no retry starts mid-run",
                test_case.description
            );

            // A person's rerun of a group leaves the group's own retry alone.
            let group_location = Box::pin(create_location(store, "products", "test-admin"))
                .await
                .expect("location");
            let mut input = snapshot(group_location);
            input.documents.insert(
                "jobs".into(),
                json!({"staging": {"description": "Stage customers", "selection": ["customers"]}}),
            );
            input.documents.insert(
                "groups".into(),
                json!({"nightly": {"description": "Build nightly", "selection": ["customers"],
                    "jobs": {"staging": []},
                    "on_failure": {"retries": 1, "retry_delay_seconds": 3600}}}),
            );
            Box::pin(publish_snapshot(store, &input))
                .await
                .expect("publish");
            let scope = (group_location, "development");
            let group = requested(group_location, "nightly");
            Box::pin(request_job_run(store, (&context, None), &group))
                .await
                .expect("request group");
            Box::pin(advance_groups(store, &lease, (&limits, scope)))
                .await
                .expect("start group");
            let member = Box::pin(claim_next_run(store, &lease, &limits, Some(scope)))
                .await
                .expect("claim staging")
                .expect("staging ready");
            finish(store, &member, (NodeOutcome::Failed, RunOutcome::Failed)).await;
            Box::pin(advance_groups(store, &lease, (&limits, scope)))
                .await
                .expect("finish group");
            assert_eq!(
                retries_of(store, group.run_id).await,
                vec![("queued".to_owned(), vec!["customers".to_owned()])],
                "{}: the failed group queues its own retry",
                test_case.description
            );
            Box::pin(request_rerun(
                store,
                (&context, None),
                &rerun(group.run_id, &[]),
            ))
            .await
            .expect("rerun the group");
            Box::pin(advance_groups(store, &lease, (&limits, scope)))
                .await
                .expect("advance after the rerun");
            assert_eq!(
                (
                    retries_of(store, group.run_id).await,
                    rows(
                        store,
                        "SELECT cancel_requested_at FROM sqb_runs WHERE rerun_of_run_id=$1 AND requested_by='system:retry'",
                        vec![Parameter::Id(group.run_id)],
                    )
                    .await[0]["cancel_requested_at"]
                        .is_null()
                ),
                (vec![("queued".to_owned(), vec!["customers".to_owned()])], true),
                "{}: a person's rerun of the group leaves the group's retry whole",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_worker_batches_with_a_failed_node_then_the_run_ending_when_the_server_applies_them_then_the_node_is_retried_at_once_and_the_run_ends_releasing_its_claims()
 {
    let retried = || vec![("queued".to_owned(), vec!["orders".to_owned()])];
    let test_cases = [
        BatchBoundaryTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_retries: retried(),
            expected_end: (retried(), "failed", 0),
        },
        BatchBoundaryTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_retries: retried(),
            expected_end: (retried(), "failed", 0),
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
                json!({"orders": {"description": "Build orders", "selection": ["orders", "customers"],
                    "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let source = JobRunRequest {
                run_id: Uuid::now_v7(),
                location_id: location,
                target: "development".into(),
                job_key: "orders".into(),
                reason: "Build".into(),
                priority: 0,
                window: None,
                full_refresh: false,
                select: Vec::new(),
                exclude: Vec::new(),
            };
            request_job_run(store, (&context, None), &source)
                .await
                .expect("request orders");
            let claim = claim_next_run(
                store,
                &lease,
                &BTreeMap::new(),
                Some((location, "development")),
            )
            .await
            .expect("claim")
            .expect("source run");
            report(store, &claim, RunChange::Started).await;
            let authority = RunAuthority::Worker {
                run_id: source.run_id,
                claim_id: claim.claim_id,
            };
            let batch = |changes: Vec<RunChange>| -> Vec<RunChangeRequest> {
                changes
                    .into_iter()
                    .map(|change| RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id: source.run_id,
                        claim_id: Some(claim.claim_id),
                        change,
                    })
                    .collect()
            };
            let nodes = batch(vec![
                RunChange::NodeStarted {
                    node_key: "orders".into(),
                },
                RunChange::NodeStarted {
                    node_key: "customers".into(),
                },
                node_finished("orders", NodeOutcome::Failed),
                node_finished("customers", NodeOutcome::Success),
            ]);
            let applied = change_run_batch(store, (authority, &nodes), None)
                .await
                .expect("node batch");
            assert!(applied.iter().all(|new| *new), "every node change is new");
            assert_eq!(
                retries_of(store, source.run_id).await,
                test_case.expected_retries,
                "{}: a failed node in a batch queues its retry at once, as it does alone",
                test_case.description
            );
            let end = batch(vec![RunChange::Finished {
                outcome: RunOutcome::Failed,
                reason: "orders failed".into(),
                reason_code: None,
                exit_code: Some(1),
            }]);
            change_run_batch(store, (authority, &end), None)
                .await
                .expect("end batch");
            let transaction = begin(store, TransactionMode::Read).await.expect("begin");
            let (transaction, runs) = query(
                transaction,
                "SELECT status, (SELECT COUNT(*) FROM sqb_write_claims c WHERE c.run_id=r.run_id) AS claims \
                 FROM sqb_runs r WHERE r.run_id=$1",
                vec![Parameter::Id(source.run_id)],
            )
            .await
            .expect("read the run");
            commit(transaction).await.expect("commit");
            let observed = (
                retries_of(store, source.run_id).await,
                runs[0]["status"].as_str().expect("a status").to_owned(),
                runs[0]["claims"].as_i64().expect("a count"),
            );
            assert_eq!(
                (observed.0, observed.1.as_str(), observed.2),
                test_case.expected_end,
                "{}: the run's end adds no second retry and releases its claims, as it does alone",
                test_case.description
            );
            close_test_store(fixture).await;
        });
        completed += 1;
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
