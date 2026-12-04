//! A run's node list says what each node did: its materialization, the rows it added or the table now holds, its progress, why it changed nothing, and which nodes never ran.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::credentials::tests::location_helpers::create_location;
use crate::runs::main::execution::change_run::change_run;
use crate::runs::main::execution::claim_next_run::claim_next_run;
use crate::runs::main::listings::list_run_nodes::list_run_nodes;
use crate::runs::models::{
    NodeAction, NodeOutcome, RunAuthority, RunChange, RunChangeRequest, RunCommand, RunOutcome,
};
use crate::runs::tests::helpers::{queue, request, rows, snapshot};
use crate::runs::tests::test_types::{
    MissingSecretNodesTestCase, NodeActionsTestCase, NodeResultsTestCase,
};
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store::main::migrate_store::migrate_store;
use crate::store::models::Parameter;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

const EXPECTED_NODES: &[crate::runs::tests::test_types::NodeResultRow] = &[
    (
        "customers",
        "success",
        Some("incremental"),
        (Some(48), None, None),
        None,
    ),
    (
        "inventory",
        "not_run",
        Some("table"),
        (None, None, None),
        None,
    ),
    (
        "orders",
        "success",
        Some("table"),
        (None, Some(500), Some(120)),
        None,
    ),
    (
        "products",
        "success",
        Some("view"),
        (None, None, None),
        Some("unchanged since its last build"),
    ),
];

/// Redaction takes the first variable after a provider named like a secret, and the provider stays readable.
const EXPECTED_SECRET_NODES: &[(&str, Option<&str>)] = &[
    (
        "customers",
        Some(
            "provider region: REGION_CODE not set (missing from the location's environment and from config/production.env)",
        ),
    ),
    ("inventory", None),
    (
        "orders",
        Some(
            "provider orders_api_key: [REDACTED], ORDERS_REGION not set (missing from the location's environment)",
        ),
    ),
    ("products", None),
];

const JANITOR_REPORTS: &[(&str, NodeOutcome, NodeAction)] = &[
    (
        "relation:analytics.old_orders",
        NodeOutcome::Success,
        NodeAction::Archived,
    ),
    (
        "relation:analytics._sqb_archive__old_inventory",
        NodeOutcome::Failed,
        NodeAction::Deleted,
    ),
    ("state:orders", NodeOutcome::Success, NodeAction::Pruned),
];
const JANITOR_NODES: &[(&str, &str, Option<&str>)] = &[
    (
        "relation:analytics._sqb_archive__old_inventory",
        "failed",
        Some("deleted"),
    ),
    ("relation:analytics.old_orders", "success", Some("archived")),
    ("state:orders", "success", Some("pruned")),
];
const CLONE_REPORTS: &[(&str, NodeOutcome, NodeAction)] = &[
    ("customers", NodeOutcome::Success, NodeAction::Cloned),
    ("orders", NodeOutcome::Warn, NodeAction::MissingInOrigin),
];
const CLONE_NODES: &[(&str, &str, Option<&str>)] = &[
    ("customers", "success", Some("cloned")),
    ("orders", "warn", Some("missing_in_origin")),
];
const PLANNED_JANITOR_NODES: &[&str] = &[
    "relation:analytics.old_inventory",
    "relation:analytics.old_orders",
];
const PLANNED_JANITOR_REPORTS: &[(&str, NodeOutcome, NodeAction)] = &[(
    "relation:analytics.old_orders",
    NodeOutcome::Success,
    NodeAction::Deleted,
)];
const PLANNED_JANITOR_RESULTS: &[(&str, &str, Option<&str>)] = &[
    ("relation:analytics.old_inventory", "not_run", None),
    ("relation:analytics.old_orders", "success", Some("deleted")),
];

#[test]
fn given_a_run_reporting_what_each_node_did_when_its_nodes_are_listed_then_rows_progress_no_change_and_not_run_read_back()
 {
    let test_cases = [
        NodeResultsTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_nodes: EXPECTED_NODES,
            expected_not_run: 1,
        },
        NodeResultsTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_nodes: EXPECTED_NODES,
            expected_not_run: 1,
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
            let mut input = snapshot(location);
            for (key, materialization) in [
                ("customers", "incremental"),
                ("inventory", "table"),
                ("orders", "table"),
                ("products", "view"),
            ] {
                input.nodes.get_mut(key).expect("node").definition =
                    json!({"materialization": materialization});
            }
            let published = publish_snapshot(store, &input).await.expect("publish");
            let pinned = request(
                (location, published.snapshot_id),
                41,
                0,
                &["customers", "inventory", "orders", "products"],
            );
            queue(store, &pinned).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("claimable");
            let finished =
                |node: &str, outcome, (rows_affected, table_rows), reason: Option<&str>| {
                    RunChange::NodeFinished {
                        node_key: node.into(),
                        outcome,
                        rows_affected,
                        table_rows,
                        no_change_reason: reason.map(str::to_owned),
                        error_code: None,
                        skipped_because_of: None,
                        error_message: None,
                        phase: None,
                        action: None,
                    }
                };
            for change in [
                RunChange::Started,
                RunChange::NodeStarted {
                    node_key: "orders".into(),
                },
                RunChange::NodeProgress {
                    node_key: "orders".into(),
                    rows_so_far: 120,
                },
                finished("orders", NodeOutcome::Success, (None, Some(500)), None),
                finished("customers", NodeOutcome::Success, (Some(48), None), None),
                finished(
                    "products",
                    NodeOutcome::Success,
                    (None, None),
                    Some("unchanged since its last build"),
                ),
                finished("inventory", NodeOutcome::NotRun, (None, None), None),
            ] {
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
            let nodes: Vec<_> = list_run_nodes(store, claim.request.run_id)
                .await
                .expect("nodes")
                .into_iter()
                .map(|node| {
                    (
                        node.node_key,
                        node.status,
                        node.materialization,
                        (node.rows_affected, node.table_rows, node.rows_so_far),
                        node.no_change_reason,
                    )
                })
                .collect();
            let expected: Vec<_> = test_case
                .expected_nodes
                .iter()
                .map(|(key, status, materialization, counts, reason)| {
                    (
                        (*key).to_owned(),
                        (*status).to_owned(),
                        materialization.map(str::to_owned),
                        *counts,
                        reason.map(str::to_owned),
                    )
                })
                .collect();
            assert_eq!(nodes, expected, "{}", test_case.description);
            let counts = rows(
                store,
                "SELECT node_counts_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(claim.request.run_id)],
            )
            .await;
            assert_eq!(
                crate::runs::tests::helpers::json_column(&counts[0]["node_counts_json"])["not_run"],
                json!(test_case.expected_not_run),
                "{}: the run counts nodes it never reached apart from skips",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_nodes_failed_for_missing_secrets_when_listed_then_only_those_unstarted_carry_their_message()
 {
    let test_cases = [
        MissingSecretNodesTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_nodes: EXPECTED_SECRET_NODES,
        },
        MissingSecretNodesTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_nodes: EXPECTED_SECRET_NODES,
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let pinned = request(
                (location, published.snapshot_id),
                42,
                0,
                &["customers", "inventory", "orders", "products"],
            );
            queue(store, &pinned).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("claimable");
            let failed = |node: &str, message: &str| {
                json!({"kind": "node_finished", "node_key": node, "outcome": "failed",
                    "rows_affected": null, "error_code": "D012", "skipped_because_of": null,
                    "error_message": message})
            };
            for change in [
                json!({"kind": "started"}),
                failed(
                    "customers",
                    "provider region: REGION_CODE not set (missing from the location's environment and from config/production.env)",
                ),
                failed(
                    "orders",
                    "provider orders_api_key: ORDERS_API_KEY, ORDERS_REGION not set (missing from the location's environment)",
                ),
                failed(
                    "inventory",
                    "Provider 'inventory' has invalid settings: input_value='north'",
                ),
                json!({"kind": "node_started", "node_key": "products"}),
                failed(
                    "products",
                    "provider catalog: north not set (missing from a node's own error)",
                ),
            ] {
                let reported: RunChangeRequest = serde_json::from_value(json!({
                    "event_id": Uuid::now_v7(), "run_id": claim.request.run_id,
                    "claim_id": claim.claim_id, "change": change,
                }))
                .expect("a worker's report body");
                change_run(
                    store,
                    RunAuthority::Worker {
                        run_id: claim.request.run_id,
                        claim_id: claim.claim_id,
                    },
                    &reported,
                )
                .await
                .expect("worker fact");
            }

            let nodes: Vec<(String, Option<String>)> = list_run_nodes(store, claim.request.run_id)
                .await
                .expect("nodes")
                .into_iter()
                .map(|node| (node.node_key, node.missing_secret))
                .collect();

            let listed: Vec<(&str, Option<&str>)> = nodes
                .iter()
                .map(|(key, message)| (key.as_str(), message.as_deref()))
                .collect();
            assert_eq!(
                listed, test_case.expected_nodes,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_clone_or_janitor_run_reporting_what_it_did_when_its_nodes_are_listed_then_each_carries_its_action()
 {
    let test_cases = [
        NodeActionsTestCase {
            description: "SQLite: janitor: the objects it finds join the run",
            backend: Backend::Sqlite,
            command: RunCommand::Janitor,
            selection: &[],
            reports: JANITOR_REPORTS,
            planned: None,
            finished: None,
            expected_nodes: JANITOR_NODES,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "SQLite: clone: frozen nodes record what was copied",
            backend: Backend::Sqlite,
            command: RunCommand::Clone,
            selection: &["customers", "orders"],
            reports: CLONE_REPORTS,
            planned: None,
            finished: None,
            expected_nodes: CLONE_NODES,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "SQLite: clone: a node outside the selection is refused",
            backend: Backend::Sqlite,
            command: RunCommand::Clone,
            selection: &["customers"],
            reports: &[("inventory", NodeOutcome::Success, NodeAction::Cloned)],
            planned: None,
            finished: None,
            expected_nodes: &[("customers", "pending", None)],
            expected_refusal: Some("node is outside the frozen run selection"),
        },
        NodeActionsTestCase {
            description: "PostgreSQL: janitor: the objects it finds join the run",
            backend: Backend::Postgres,
            command: RunCommand::Janitor,
            selection: &[],
            reports: JANITOR_REPORTS,
            planned: None,
            finished: None,
            expected_nodes: JANITOR_NODES,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "PostgreSQL: clone: frozen nodes record what was copied",
            backend: Backend::Postgres,
            command: RunCommand::Clone,
            selection: &["customers", "orders"],
            reports: CLONE_REPORTS,
            planned: None,
            finished: None,
            expected_nodes: CLONE_NODES,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "PostgreSQL: clone: a node outside the selection is refused",
            backend: Backend::Postgres,
            command: RunCommand::Clone,
            selection: &["customers"],
            reports: &[("inventory", NodeOutcome::Success, NodeAction::Cloned)],
            planned: None,
            finished: None,
            expected_nodes: &[("customers", "pending", None)],
            expected_refusal: Some("node is outside the frozen run selection"),
        },
        NodeActionsTestCase {
            description: "SQLite: clone: nodes outside the plan leave the run, which then succeeds",
            backend: Backend::Sqlite,
            command: RunCommand::Clone,
            selection: &["customers", "inventory", "orders"],
            reports: CLONE_REPORTS,
            planned: Some(&["customers", "orders"]),
            finished: Some(RunOutcome::Warn),
            expected_nodes: CLONE_NODES,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "SQLite: janitor: planned objects join the run and the unreported one is not run",
            backend: Backend::Sqlite,
            command: RunCommand::Janitor,
            selection: &[],
            reports: PLANNED_JANITOR_REPORTS,
            planned: Some(PLANNED_JANITOR_NODES),
            finished: Some(RunOutcome::Failed),
            expected_nodes: PLANNED_JANITOR_RESULTS,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "SQLite: clone: a plan outside the selection is refused",
            backend: Backend::Sqlite,
            command: RunCommand::Clone,
            selection: &["customers"],
            reports: &[],
            planned: Some(&["customers", "inventory"]),
            finished: None,
            expected_nodes: &[("customers", "pending", None)],
            expected_refusal: Some("node is outside the frozen run selection"),
        },
        NodeActionsTestCase {
            description: "SQLite: build: a planned node set is refused",
            backend: Backend::Sqlite,
            command: RunCommand::Build,
            selection: &["customers"],
            reports: &[],
            planned: Some(&["customers"]),
            finished: None,
            expected_nodes: &[("customers", "pending", None)],
            expected_refusal: Some("only clone and janitor runs report their planned nodes"),
        },
        NodeActionsTestCase {
            description: "PostgreSQL: clone: nodes outside the plan leave the run, which then succeeds",
            backend: Backend::Postgres,
            command: RunCommand::Clone,
            selection: &["customers", "inventory", "orders"],
            reports: CLONE_REPORTS,
            planned: Some(&["customers", "orders"]),
            finished: Some(RunOutcome::Warn),
            expected_nodes: CLONE_NODES,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "PostgreSQL: janitor: planned objects join the run and the unreported one is not run",
            backend: Backend::Postgres,
            command: RunCommand::Janitor,
            selection: &[],
            reports: PLANNED_JANITOR_REPORTS,
            planned: Some(PLANNED_JANITOR_NODES),
            finished: Some(RunOutcome::Failed),
            expected_nodes: PLANNED_JANITOR_RESULTS,
            expected_refusal: None,
        },
        NodeActionsTestCase {
            description: "PostgreSQL: clone: a plan outside the selection is refused",
            backend: Backend::Postgres,
            command: RunCommand::Clone,
            selection: &["customers"],
            reports: &[],
            planned: Some(&["customers", "inventory"]),
            finished: None,
            expected_nodes: &[("customers", "pending", None)],
            expected_refusal: Some("node is outside the frozen run selection"),
        },
        NodeActionsTestCase {
            description: "PostgreSQL: build: a planned node set is refused",
            backend: Backend::Postgres,
            command: RunCommand::Build,
            selection: &["customers"],
            reports: &[],
            planned: Some(&["customers"]),
            finished: None,
            expected_nodes: &[("customers", "pending", None)],
            expected_refusal: Some("only clone and janitor runs report their planned nodes"),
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
            let published = publish_snapshot(store, &snapshot(location))
                .await
                .expect("publish");
            let mut pinned = request(
                (location, published.snapshot_id),
                42,
                0,
                test_case.selection,
            );
            pinned.command = test_case.command;
            queue(store, &pinned).await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("elect")
                .expect("leader");
            let claim = claim_next_run(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("claimable");
            let worker = RunAuthority::Worker {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            };
            let planned = test_case.planned.map(|nodes| RunChange::NodesPlanned {
                node_keys: nodes.iter().map(|node| (*node).to_owned()).collect(),
            });
            let finished = test_case.finished.map(|outcome| RunChange::Finished {
                outcome,
                reason: String::new(),
                exit_code: Some(i64::from(outcome != RunOutcome::Warn)),
            });
            let reports =
                test_case
                    .reports
                    .iter()
                    .map(|(node, outcome, action)| RunChange::NodeFinished {
                        node_key: (*node).into(),
                        outcome: *outcome,
                        rows_affected: None,
                        table_rows: None,
                        no_change_reason: None,
                        error_code: None,
                        skipped_because_of: None,
                        error_message: None,
                        phase: None,
                        action: Some(*action),
                    });
            let changes = std::iter::once(RunChange::Started)
                .chain(planned)
                .chain(reports)
                .chain(finished);
            let mut refusal: Option<String> = None;
            for change in changes {
                let result = change_run(
                    store,
                    worker,
                    &RunChangeRequest {
                        event_id: Uuid::now_v7(),
                        run_id: claim.request.run_id,
                        claim_id: Some(claim.claim_id),
                        change,
                    },
                )
                .await;
                refusal = refusal.or(result.err().map(|error| error.to_string()));
            }
            assert_eq!(
                refusal.as_deref().map(|refusal| test_case
                    .expected_refusal
                    .is_some_and(|expected| refusal.contains(expected))),
                test_case.expected_refusal.map(|_| true),
                "{}: {refusal:?}",
                test_case.description
            );
            let nodes: Vec<(String, String, Option<&str>)> =
                list_run_nodes(store, claim.request.run_id)
                    .await
                    .expect("nodes")
                    .into_iter()
                    .map(|node| {
                        (
                            node.node_key,
                            node.status,
                            node.action.map(NodeAction::as_str),
                        )
                    })
                    .collect();
            let expected: Vec<(String, String, Option<&str>)> = test_case
                .expected_nodes
                .iter()
                .map(|(key, status, action)| ((*key).to_owned(), (*status).to_owned(), *action))
                .collect();
            assert_eq!(nodes, expected, "{}", test_case.description);
            close_test_store(fixture).await;
        });
    }
}
