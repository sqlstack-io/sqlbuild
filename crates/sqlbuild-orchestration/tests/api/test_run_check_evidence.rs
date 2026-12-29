//! A run's check results say what their count counts, and a person with view.evidence reads the rows the run kept.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::time::Duration;

use chrono::Utc;
use serde_json::json;
use sqlbuild_recall::records::models::{InvocationContext, RowEnvelope};
use sqlbuild_recall::settings::models::AuditEvidence;
use sqlbuild_recall::writer::main::start_recall_session::start_recall_session;
use sqlbuild_recall::writer::models::SessionConfig;

use crate::api::tests::helpers::{audit_completed_event, ignored_audit_event, start_api, stop_api};
use crate::api::tests::test_types::RunCheckEvidenceTestCase;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_output::tests::helpers::{claimed_run, reader};
use crate::warehouse_history::main::runs::read_person_run_check_evidence::read_person_run_check_evidence;
use crate::worker::main::connect_run_process::connect_run_process;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_store::store::errors::ControlError;

#[test]
fn given_a_runs_check_results_when_a_person_reads_them_then_counts_say_what_they_count_and_kept_rows_need_view_evidence()
 {
    let test_cases = [
        RunCheckEvidenceTestCase {
            description: "SQLite check results",
            backend: Backend::Sqlite,
            expected_checks: vec![
                ("not_null(order_id)", 1, "row with a null", Some(1)),
                ("orders_positive", 3, "failing rows", None),
                ("unique(order_id)", 600, "duplicated values", Some(2)),
            ],
            expected_ignored: vec![
                ("not_null(order_id)", Some(true)),
                ("orders_positive", None),
                ("unique(order_id)", None),
            ],
            expected_columns: vec!["duplicate_count", "note", "order_id"],
            expected_rows: json!([[2, null, 7], [3, "two refunds", 9]]),
        },
        RunCheckEvidenceTestCase {
            description: "PostgreSQL check results",
            backend: Backend::Postgres,
            expected_checks: vec![
                ("not_null(order_id)", 1, "row with a null", Some(1)),
                ("orders_positive", 3, "failing rows", None),
                ("unique(order_id)", 600, "duplicated values", Some(2)),
            ],
            expected_ignored: vec![
                ("not_null(order_id)", Some(true)),
                ("orders_positive", None),
                ("unique(order_id)", None),
            ],
            expected_columns: vec!["duplicate_count", "note", "order_id"],
            expected_rows: json!([[2, null, 7], [3, "two refunds", 9]]),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            let (location, claim) = claimed_run(store).await;
            let (context, admin) = reader(store).await;
            let token = issue_token(
                store,
                &context,
                CredentialScope::Run {
                    run_id: claim.request.run_id,
                    claim_id: claim.claim_id,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("worker token");
            let api = start_api(store).await;
            let worker = connect_worker(
                &api.url,
                &token.bearer,
                (claim.request.run_id, claim.claim_id),
            )
            .expect("worker connection");

            // The worker's own writer: it keeps an error's rows and drops a warning's.
            let hosted = worker.recall_store();
            let summary = tokio::task::spawn_blocking(move || {
                let session = start_recall_session(SessionConfig {
                    store: hosted,
                    envelope: RowEnvelope {
                        invocation_id: "execution".into(),
                        invocation_started_at: "2026-01-02T03:04:05Z".into(),
                        producer_version: "test-version".into(),
                    },
                    context: InvocationContext {
                        command: Some("build".into()),
                        ..Default::default()
                    },
                    retention_days: 30,
                    shutdown_timeout: Duration::from_secs(10),
                    diagnostics_min_severity: "debug".into(),
                    max_output_bytes: None,
                    heartbeat_interval: Duration::from_secs(60),
                    setup_budget: Duration::from_secs(2),
                    maintenance: false,
                    defer_context: false,
                    heartbeats_after_context: false,
                    maintenance_owner: "test-worker".into(),
                    audit_evidence: AuditEvidence::Error,
                });
                for event in [
                    audit_completed_event(
                        ("unique(order_id)", "unique", "r-unique"),
                        ("error", 600),
                        json!([
                            {"order_id": 7, "duplicate_count": 2},
                            {"order_id": 9, "duplicate_count": 3, "note": "two refunds"},
                        ]),
                    ),
                    ignored_audit_event(&audit_completed_event(
                        ("not_null(order_id)", "not_null", "r-null"),
                        ("error", 1),
                        json!([{"order_id": null}]),
                    )),
                    audit_completed_event(
                        ("orders_positive", "orders_positive", "r-positive"),
                        ("warn", 3),
                        json!([{"amount": -1}]),
                    ),
                ] {
                    session.publish_event(&event).expect("queue audit result");
                }
                session.close()
            })
            .await
            .expect("writer thread");
            assert!(summary.flush_complete, "{summary:?}");

            let run_key = (location, "development", claim.request.run_id);
            let events = read_person_run_events::<Action, SqlRunHost>(
                store,
                (&context, admin),
                (run_key, (0, 1000, &["audit_completed".to_owned()])),
                DefaultRole::None,
            )
            .await
            .expect("run events")
            .expect("run");
            let mut checks: Vec<(&str, i64, &str, Option<i64>)> = events
                .iter()
                .map(|event| {
                    (
                        event.check_name.as_deref().unwrap_or_default(),
                        event.check_rows.unwrap_or_default(),
                        event.check_rows_are.as_deref().unwrap_or_default(),
                        event.check_evidence_rows,
                    )
                })
                .collect();
            checks.sort();
            assert_eq!(
                checks, test_case.expected_checks,
                "{}: each count says what it counts, agreeing with it, and how many rows were kept",
                test_case.description
            );

            let mut ignored_checks: Vec<(&str, Option<bool>)> = events
                .iter()
                .map(|event| {
                    (
                        event.check_name.as_deref().unwrap_or_default(),
                        event.check_ignored,
                    )
                })
                .collect();
            ignored_checks.sort();
            assert_eq!(
                ignored_checks, test_case.expected_ignored,
                "{}: a failure its build let through says so, on either backend",
                test_case.description
            );

            let read = async |principal, result_id: &str| {
                read_person_run_check_evidence(
                    store,
                    (&context, principal),
                    (run_key, result_id),
                    DefaultRole::None,
                )
                .await
            };
            let unique = read(admin, "r-unique")
                .await
                .expect("kept rows")
                .expect("the run's result");
            assert_eq!(
                (
                    unique.columns.clone(),
                    json!(unique.rows),
                    unique.truncated.as_deref(),
                    unique.binding_key.as_str()
                ),
                (
                    test_case
                        .expected_columns
                        .iter()
                        .map(|column| (*column).to_owned())
                        .collect(),
                    test_case.expected_rows.clone(),
                    Some("true"),
                    "b-unique(order_id)"
                ),
                "{}: every key in sorted order, cells aligned, a missing key null",
                test_case.description
            );
            let dropped = read(admin, "r-positive")
                .await
                .expect("a warning's rows")
                .expect("the run's result");
            assert!(
                dropped.rows.is_empty() && dropped.columns.is_empty(),
                "{}: a result whose rows were not kept reads as none",
                test_case.description
            );
            assert!(
                read(admin, "r-other")
                    .await
                    .expect("unknown result")
                    .is_none(),
                "{}: a result the run doesn't have is not found",
                test_case.description
            );

            // A viewer may see the run, not the rows it found.
            let viewer = create_principal(store, &context, "orders-viewer")
                .await
                .expect("viewer");
            assert!(
                assign_builtin_role::<Action>(
                    store,
                    (&context, admin),
                    &RoleAssignmentRequest {
                        principal_id: viewer,
                        role: BuiltinRole::Viewer.into(),
                        location_id: Some(location),
                        target: None,
                        revoke: false,
                    },
                )
                .await
                .expect("viewer role")
            );
            let viewer_context = AuditContext {
                actor: "orders-viewer".into(),
                ..context.clone()
            };
            let refused = read_person_run_check_evidence(
                store,
                (&viewer_context, viewer),
                (run_key, "r-unique"),
                DefaultRole::None,
            )
            .await;
            assert!(
                matches!(refused, Err(ControlError::Denied { .. })),
                "{}: the rows need view.evidence, not {refused:?}",
                test_case.description
            );

            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
