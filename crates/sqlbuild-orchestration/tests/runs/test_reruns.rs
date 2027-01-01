//! Terminal retries retain their snapshot and independent limits without repeating successful work.

use crate::runs::models::SqlRunHost;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use std::collections::{BTreeMap, BTreeSet};

use crate::runs::main::{
    listings::list_runs::list_runs, requests::request_job_run::request_job_run,
    requests::request_rerun::request_rerun,
};
use crate::runs::models::{JobRunRequest, RunChange, RunChangeRequest, RunWindow};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::models::RerunRequest;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{NodeOutcome, RunOrigin};
use dagnet_store::store::models::Parameter;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::tests::claim_helpers::{slot_counts, succeed};
use crate::runs::tests::helpers::snapshot;
use crate::runs::tests::helpers::{json_column, rows, selected_nodes};
use crate::runs::tests::test_types::{
    CancelledRerunTestCase, JanitorRerunTestCase, RerunExecutionTestCase, RunLifecycleTestCase,
    TransactionFault,
};

#[test]
fn given_a_failed_group_when_rerun_after_redeploy_then_only_unfinished_nodes_retry_atomically() {
    let test_cases = [
        RunLifecycleTestCase {
            description: "SQLite pinned group rerun",
            backend: Backend::Sqlite,
            expected_status: RunStatus::Success,
        },
        RunLifecycleTestCase {
            description: "PostgreSQL pinned group rerun",
            backend: Backend::Postgres,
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
            let context = AuditContext {
                actor: "test-operator".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let mut input = snapshot(location);
            let mut managed = input.nodes["orders"].clone();
            managed.kind = "source".into();
            managed.definition = json!({"entry": {"loader": "load_raw_orders"}});
            input.nodes.insert("source:raw_orders".into(), managed);
            input
                .nodes
                .get_mut("orders")
                .expect("orders model")
                .definition = json!({
                "materialization": "incremental",
                "config": {"cursor": "order_id"},
                "deps": ["source:raw_orders"],
            });
            // Lineage orders the group: shipments reads orders and inventory reads products, so
            // marts waits for staging only through completed, never directly.
            let mut shipments = input.nodes["products"].clone();
            shipments.definition["deps"] = json!(["orders"]);
            input.nodes.insert("shipments".into(), shipments);
            input
                .nodes
                .get_mut("inventory")
                .expect("inventory model")
                .definition["deps"] = json!(["products"]);
            input.documents.insert("jobs".into(), json!({
                "staging": {"description": "Stage orders", "selection": ["orders", "customers"], "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 100}}, "settings": {"vars": {"batch": 23}}},
                "marts": {"description": "Build inventory", "selection": ["inventory"], "job_concurrency_limits": {"inventory_limit": {"amount": 1, "limit": 100}}},
                "completed": {"description": "Build products and shipments", "selection": ["products", "shipments"]}
            }));
            input.documents.insert("groups".into(), json!({"daily_orders": {
                "description": "Build daily orders", "selection": ["customers", "orders", "inventory", "products", "shipments"],
                "job_concurrency_limits": {"warehouse": {"amount": 1, "limit": 100}}, "jobs": {"staging": [], "marts": ["completed"], "completed": ["staging"]},
                "pin_version": true
            }}));
            let published = publish_snapshot(store, &input).await.expect("publish");
            let source_id = Uuid::now_v7();
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: source_id,
                    location_id: location,
                    target: "development".into(),
                    job_key: "daily_orders".into(),
                    reason: "Build orders".into(),
                    priority: 1,
                    window: Some(RunWindow::Integer { start: -3, end: 11 }),
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request group");
            let retry = RerunRequest {
                run_id: Uuid::from_u128(1),
                source_run_id: source_id,
                from_failure: true,
                reason: "Retry failed orders".into(),
                priority: 7,
                nodes: Vec::new(),
            };
            assert!(
                request_rerun(store, (&context, None), &retry)
                    .await
                    .is_err(),
                "a live source cannot be rerun"
            );
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let limits = BTreeMap::from([
                (
                    "warehouse".into(),
                    std::num::NonZeroU32::new(1).expect("positive capacity"),
                ),
                (
                    "inventory_limit".into(),
                    std::num::NonZeroU32::new(1).expect("positive capacity"),
                ),
            ]);
            let scope = (location, "development");
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("admit source");
            let node_outcomes = BTreeMap::from([
                ("products", NodeOutcome::Success),
                ("shipments", NodeOutcome::Success),
                ("orders", NodeOutcome::Failed),
                ("customers", NodeOutcome::Cancelled),
                ("inventory", NodeOutcome::Skipped),
            ]);
            let job_outcomes = BTreeMap::from([
                ("staging", RunOutcome::Failed),
                ("completed", RunOutcome::Success),
                ("marts", RunOutcome::Failed),
            ]);
            for _ in 0..3 {
                let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim source")
                    .expect("ready child");
                let mut changes = vec![RunChange::Started];
                for node in &claim.request.selection {
                    let outcome = node_outcomes[node.as_str()];
                    changes.push(RunChange::NodeFinished {
                        node_key: node.clone(),
                        outcome,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: None,
                        skipped_because_of: (outcome == NodeOutcome::Skipped)
                            .then(|| "orders".into()),
                        error_message: None,
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                        soft_skip: false,
                    });
                }
                changes.push(RunChange::Finished {
                    outcome: job_outcomes[claim.request.job_key.as_deref().expect("source job")],
                    reason: "synthetic source outcome".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                });
                for change in changes {
                    change_run::<SqlRunHost>(
                        store,
                        RunAuthority::RunProcess {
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
                    .expect("source worker fact");
                }
            }
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("finish source");
            assert_eq!(
                list_runs(store, scope, 20)
                    .await
                    .expect("list completed source")
                    .runs
                    .iter()
                    .find(|run| run.run_id == source_id)
                    .expect("source exists")
                    .status,
                RunStatus::Failed
            );
            input.generation = 2;
            input.image_id = Some("sha256:synthetic-orders-image-2".into());
            input.documents.get_mut("jobs").expect("job declarations")["staging"]["settings"] =
                json!({"vars": {"batch": 91}});
            publish_snapshot(store, &input).await.expect("redeploy");
            let fault = TransactionFault {
                description: "rerun audit failure",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "",
                sqlite_body: "SELECT RAISE(ABORT,'injected audit failure')",
                postgres_body: "RAISE EXCEPTION 'injected audit failure'",
            };
            install_fault(store, &fault).await;
            assert!(
                request_rerun(store, (&context, None), &retry)
                    .await
                    .is_err()
            );
            remove_fault(store, &fault).await;
            assert_eq!(
                list_runs(store, scope, 20)
                    .await
                    .expect("list rolled-back runs")
                    .runs
                    .len(),
                4,
                "audit failure rolls back parent and all children"
            );
            let (first, again) = tokio::join!(
                request_rerun(store, (&context, None), &retry),
                request_rerun(store, (&context, None), &retry)
            );
            assert_ne!(first.expect("rerun"), again.expect("replica retry"));
            let changed = RerunRequest {
                from_failure: false,
                ..retry.clone()
            };
            assert!(
                request_rerun(store, (&context, None), &changed)
                    .await
                    .is_err()
            );
            let other = AuditContext {
                actor: "other-operator".into(),
                ..context.clone()
            };
            assert!(request_rerun(store, (&other, None), &retry).await.is_err());
            let settings = BTreeMap::from([
                (
                    "staging",
                    BTreeMap::from([("vars".into(), json!({"batch": 23}))]),
                ),
                ("completed", BTreeMap::new()),
                ("marts", BTreeMap::new()),
            ]);
            for execution in [
                RerunExecutionTestCase {
                    description: "failure retry omits only successful nodes",
                    request: retry.clone(),
                    expected_applied: false,
                    expected_selection: ["orders", "inventory", "customers"]
                        .map(str::to_owned)
                        .into(),
                    expected_jobs: &["staging", "marts"],
                },
                RerunExecutionTestCase {
                    description: "full retry retains all original nodes",
                    request: RerunRequest {
                        run_id: Uuid::now_v7(),
                        from_failure: false,
                        ..retry.clone()
                    },
                    expected_applied: true,
                    expected_selection: [
                        "orders",
                        "inventory",
                        "customers",
                        "products",
                        "shipments",
                    ]
                    .map(str::to_owned)
                    .into(),
                    expected_jobs: &["staging", "completed", "marts"],
                },
            ] {
                let request = execution.request;
                assert_eq!(
                    request_rerun(store, (&context, None), &request)
                        .await
                        .expect("publish rerun"),
                    execution.expected_applied,
                    "{}",
                    execution.description
                );
                let runs = list_runs(store, scope, 20).await.expect("list reruns").runs;
                assert!(
                    runs.iter()
                        .filter(|run| {
                            run.run_id == request.run_id
                                || run.parent_run_id == Some(request.run_id)
                        })
                        .all(|run| run.rewrite_history),
                    "{}: a backfill's rerun and its children record that they rewrite history",
                    execution.description
                );
                assert_eq!(
                    selected_nodes(store, request.run_id).await,
                    execution.expected_selection
                );
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("admit rerun");
                let mut selected: BTreeSet<String> = BTreeSet::new();
                for expected_job in execution.expected_jobs {
                    let claim = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                        .await
                        .expect("claim rerun")
                        .expect("ready retry child");
                    assert_eq!(
                        claim.request.job_key.as_deref(),
                        Some(*expected_job),
                        "a completed intermediate job must not erase its ancestor's wait boundary"
                    );
                    assert_eq!(claim.request.snapshot_id, published.snapshot_id);
                    assert_eq!(
                        claim.request.image_id,
                        Some("sha256:synthetic-orders-image".into())
                    );
                    assert_eq!(claim.request.origin, RunOrigin::Rerun);
                    assert_eq!(claim.request.priority, 7);
                    assert_eq!(
                        claim.request.chain_run_id,
                        Some(Uuid::new_v5(&source_id, expected_job.as_bytes())),
                        "a rerun's member run keeps the first run of its own chain: the source's member"
                    );
                    assert_eq!(claim.request.settings, settings[expected_job]);
                    assert_eq!(
                        claim.request.window,
                        Some(RunWindow::Integer { start: -3, end: 11 })
                    );
                    run_execution(
                        store,
                        (claim.request.run_id, claim.claim_id),
                        StaleClaimTimeout::default(),
                    )
                    .await
                    .expect("a member reads its execution though a job it runs after was left out")
                    .expect("claimed");
                    selected.extend(claim.request.selection.iter().cloned());
                    succeed(store, &claim).await;
                }
                assert_eq!(selected, execution.expected_selection);
                advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                    .await
                    .expect("finish rerun");
                let listed = list_runs(store, scope, 20)
                    .await
                    .expect("list finished reruns")
                    .runs;
                let finished = listed
                    .iter()
                    .find(|run| run.run_id == request.run_id)
                    .expect("finished rerun exists");
                assert_eq!(
                    finished.status, test_case.expected_status,
                    "{}",
                    test_case.description
                );
                assert_eq!(
                    finished.window,
                    Some(RunWindow::Integer { start: -3, end: 11 }),
                    "a rerun of a backfill is listed with its window"
                );
                assert!(slot_counts(store).await.is_empty());
                assert!(
                    !request_rerun(store, (&context, None), &request)
                        .await
                        .expect("completed transport retry")
                );
                let successful = RerunRequest {
                    run_id: Uuid::now_v7(),
                    source_run_id: request.run_id,
                    from_failure: true,
                    ..request.clone()
                };
                assert!(
                    request_rerun(store, (&context, None), &successful)
                        .await
                        .is_err(),
                    "successful work has nothing to retry from failure"
                );
            }
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_cancelled_nodes_when_rerunning_from_failure_then_every_unfinished_node_runs_and_only_uncancelled_runs_retry()
 {
    let test_cases = [
        CancelledRerunTestCase {
            description: "a person cancels mid-chain",
            outcomes: [
                NodeOutcome::Success,
                NodeOutcome::Cancelled,
                NodeOutcome::Cancelled,
            ],
            run_outcome: RunOutcome::Cancelled,
            cancel_requests: 1,
            expected_retried: vec![],
            expected_rerun: vec!["inventory", "orders"],
        },
        CancelledRerunTestCase {
            description: "a person cancels after a failure",
            outcomes: [
                NodeOutcome::Success,
                NodeOutcome::Failed,
                NodeOutcome::Cancelled,
            ],
            run_outcome: RunOutcome::Failed,
            cancel_requests: 1,
            expected_retried: vec![],
            expected_rerun: vec!["inventory", "orders"],
        },
        CancelledRerunTestCase {
            description: "a failed run nobody cancelled retries its cancelled node too",
            outcomes: [
                NodeOutcome::Failed,
                NodeOutcome::Cancelled,
                NodeOutcome::Cancelled,
            ],
            run_outcome: RunOutcome::Failed,
            cancel_requests: 0,
            expected_retried: vec!["customers", "inventory", "orders"],
            expected_rerun: vec!["customers", "inventory", "orders"],
        },
        CancelledRerunTestCase {
            description: "a run with a success nobody cancelled retries failed and cancelled nodes",
            outcomes: [
                NodeOutcome::Success,
                NodeOutcome::Failed,
                NodeOutcome::Cancelled,
            ],
            run_outcome: RunOutcome::Failed,
            cancel_requests: 0,
            expected_retried: vec!["inventory", "orders"],
            expected_rerun: vec!["inventory", "orders"],
        },
        CancelledRerunTestCase {
            description: "a stopped worker with only cancelled nodes left retries them",
            outcomes: [
                NodeOutcome::Success,
                NodeOutcome::Cancelled,
                NodeOutcome::Cancelled,
            ],
            run_outcome: RunOutcome::Failed,
            cancel_requests: 0,
            expected_retried: vec!["inventory", "orders"],
            expected_rerun: vec!["inventory", "orders"],
        },
    ];
    for test_case in test_cases {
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
                let context = AuditContext {
                    actor: "test-operator".into(),
                    granting_role: "control-store-owner".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                };
                let mut input = snapshot(location);
                input.documents.insert(
                    "jobs".into(),
                    json!({"chain": {"description": "Build the chain",
                        "selection": ["customers", "inventory", "orders"],
                        "on_failure": {"retries": 1, "retry_delay_seconds": 0}}}),
                );
                publish_snapshot(store, &input).await.expect("publish");
                let lease = acquire_lease(store, (Uuid::now_v7(), None))
                    .await
                    .expect("elect")
                    .expect("leader");
                let source_id = Uuid::now_v7();
                request_job_run(
                    store,
                    (&context, None),
                    &JobRunRequest {
                        run_id: source_id,
                        location_id: location,
                        target: "development".into(),
                        job_key: "chain".into(),
                        reason: "Build the chain".into(),
                        priority: 0,
                        window: None,
                        full_refresh: false,
                        select: Vec::new(),
                        exclude: Vec::new(),
                    },
                )
                .await
                .expect("request the chain");
                let limits = BTreeMap::new();
                let scope = (location, "development");
                let source = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                    .await
                    .expect("claim")
                    .expect("source run");
                let worker = || RunAuthority::RunProcess {
                    run_id: source_id,
                    claim_id: source.claim_id,
                };
                let change = |claim_id, change| RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: source_id,
                    claim_id,
                    change,
                };
                let claimed = Some(source.claim_id);
                change_run::<SqlRunHost>(store, worker(), &change(claimed, RunChange::Started))
                    .await
                    .expect("start");
                for _ in 0..test_case.cancel_requests {
                    let requested = RunChange::CancelRequested {
                        actor: "test-operator".into(),
                        reason: "Stop".into(),
                    };
                    change_run::<SqlRunHost>(
                        store,
                        RunAuthority::Operator(&context),
                        &change(None, requested),
                    )
                    .await
                    .expect("cancel");
                }
                for (node, outcome) in source.request.selection.iter().zip(test_case.outcomes) {
                    let finished = RunChange::NodeFinished {
                        node_key: node.clone(),
                        outcome,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: None,
                        skipped_because_of: None,
                        error_message: None,
                        phase: None,
                        action: None,
                        warnings: Vec::new(),
                        soft_skip: false,
                    };
                    change_run::<SqlRunHost>(store, worker(), &change(claimed, finished))
                        .await
                        .expect("finish a node");
                }
                let ended = RunChange::Finished {
                    outcome: test_case.run_outcome,
                    reason: "synthetic worker exit".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                };
                change_run::<SqlRunHost>(store, worker(), &change(claimed, ended))
                    .await
                    .expect("finish the run");
                let retried: Vec<String> =
                    claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                        .await
                        .expect("look for a retry")
                        .map(|retry| retry.request.selection.into_iter().collect())
                        .unwrap_or_default();
                assert_eq!(
                    retried, test_case.expected_retried,
                    "{}",
                    test_case.description
                );
                let rerun = RerunRequest {
                    run_id: Uuid::now_v7(),
                    source_run_id: source_id,
                    from_failure: true,
                    reason: "Finish the chain".into(),
                    priority: 0,
                    nodes: Vec::new(),
                };
                request_rerun(store, (&context, None), &rerun)
                    .await
                    .expect("rerun from failure");
                let requested = selected_nodes(store, rerun.run_id).await;
                let selection: BTreeSet<&str> = requested.iter().map(String::as_str).collect();
                let expected: BTreeSet<&str> = test_case.expected_rerun.iter().copied().collect();
                assert_eq!(selection, expected, "{}", test_case.description);
                close_test_store(fixture).await;
            });
        }
    }
}

#[test]
fn given_a_janitor_run_when_rerun_then_the_rerun_claims_its_whole_target_again() {
    let whole_target: &[&str] = &["customers", "inventory", "orders", "products"];
    let test_cases = [
        JanitorRerunTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_write_set: whole_target,
        },
        JanitorRerunTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_write_set: whole_target,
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
                json!({"tidy": {"description": "Clean up", "selection": [],
                    "work": {"janitor": {}}}}),
            );
            publish_snapshot(store, &input).await.expect("publish");
            let source_id = Uuid::now_v7();
            request_job_run(
                store,
                (&context, None),
                &JobRunRequest {
                    run_id: source_id,
                    location_id: location,
                    target: "development".into(),
                    job_key: "tidy".into(),
                    reason: "Clean up".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("request the janitor");
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let source = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("the janitor run");
            for change in [
                RunChange::Started,
                RunChange::Finished {
                    outcome: RunOutcome::Failed,
                    reason: "synthetic worker exit".into(),
                    reason_code: None,
                    exit_code: Some(1),
                    help: None,
                },
            ] {
                change_run::<SqlRunHost>(
                    store,
                    RunAuthority::RunProcess {
                        run_id: source_id,
                        claim_id: source.claim_id,
                    },
                    &RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id: source_id,
                        claim_id: Some(source.claim_id),
                        change,
                    },
                )
                .await
                .expect("end the janitor run");
            }
            let rerun = RerunRequest {
                run_id: Uuid::now_v7(),
                source_run_id: source_id,
                from_failure: false,
                reason: "Clean up again".into(),
                priority: 0,
                nodes: Vec::new(),
            };
            request_rerun(store, (&context, None), &rerun)
                .await
                .expect("rerun the janitor");
            let requested = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(rerun.run_id)],
            )
            .await;
            let write_set = json_column(&requested[0]["request_json"])["write_set"].clone();
            assert_eq!(
                write_set,
                json!(test_case.expected_write_set),
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
