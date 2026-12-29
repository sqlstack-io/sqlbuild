//! A worker refuses a run request with any part its release can't read, an unknown field or variant at any depth, failing the run with why, rather than run part of what was asked.

use crate::runs::models::SqlRunHost;
use std::collections::BTreeMap;

use chrono::Utc;
use uuid::Uuid;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::api::tests::newer_server_helpers::{newer_server, refusal};
use crate::api::tests::test_types::NewerServerTestCase;
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::listings::list_runs::list_runs;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::runs::tests::helpers::{queue, request, snapshot};
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::worker::main::connect_run_process::connect_run_process;
use crate::worker::main::start_worker::start_worker;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;

#[test]
fn given_a_newer_server_when_a_worker_fetches_its_execution_then_an_unreadable_part_fails_the_run()
{
    let test_cases = [
        NewerServerTestCase {
            description: "SQLite: an execution of the current shape starts",
            backend: Backend::Sqlite,
            edit: None,
            expected_status: RunStatus::Running,
            expected_unreadable: None,
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "SQLite: an unknown top-level field fails the run",
            backend: Backend::Sqlite,
            edit: Some((&["added_by_newer_server"], "true")),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some("unknown field `added_by_newer_server`"),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "SQLite: an unknown field in the request fails the run",
            backend: Backend::Sqlite,
            edit: Some((&["claim", "request", "added_by_newer_server"], "true")),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some("unknown field `claim.request.added_by_newer_server`"),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "SQLite: an unknown command fails the run",
            backend: Backend::Sqlite,
            edit: Some((
                &["claim", "request", "command"],
                r#""added_by_newer_server""#,
            )),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some(
                "unknown variant `added_by_newer_server` in `claim.request.command`",
            ),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "SQLite: an unknown field in the window fails the run",
            backend: Backend::Sqlite,
            edit: Some((
                &["claim", "request", "window"],
                r#"{"kind": "integer", "start": 1, "end": 2, "added_by_newer_server": true}"#,
            )),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some(
                "unknown field `added_by_newer_server` in `claim.request.window`",
            ),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "PostgreSQL: an execution of the current shape starts",
            backend: Backend::Postgres,
            edit: None,
            expected_status: RunStatus::Running,
            expected_unreadable: None,
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "PostgreSQL: an unknown top-level field fails the run",
            backend: Backend::Postgres,
            edit: Some((&["added_by_newer_server"], "true")),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some("unknown field `added_by_newer_server`"),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "PostgreSQL: an unknown field in the request fails the run",
            backend: Backend::Postgres,
            edit: Some((&["claim", "request", "added_by_newer_server"], "true")),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some("unknown field `claim.request.added_by_newer_server`"),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "PostgreSQL: an unknown command fails the run",
            backend: Backend::Postgres,
            edit: Some((
                &["claim", "request", "command"],
                r#""added_by_newer_server""#,
            )),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some(
                "unknown variant `added_by_newer_server` in `claim.request.command`",
            ),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "PostgreSQL: an unknown field in the window fails the run",
            backend: Backend::Postgres,
            edit: Some((
                &["claim", "request", "window"],
                r#"{"kind": "integer", "start": 1, "end": 2, "added_by_newer_server": true}"#,
            )),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some(
                "unknown field `added_by_newer_server` in `claim.request.window`",
            ),
            busy_then_older: false,
        },
        NewerServerTestCase {
            description: "SQLite: an older server busy until the last attempt still records the failure without its reason code",
            backend: Backend::Sqlite,
            edit: Some((&["added_by_newer_server"], "true")),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some("unknown field `added_by_newer_server`"),
            busy_then_older: true,
        },
        NewerServerTestCase {
            description: "PostgreSQL: an older server busy until the last attempt still records the failure without its reason code",
            backend: Backend::Postgres,
            edit: Some((&["added_by_newer_server"], "true")),
            expected_status: RunStatus::Failed,
            expected_unreadable: Some("unknown field `added_by_newer_server`"),
            busy_then_older: true,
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
            let baseline = snapshot(location);
            let publication = publish_snapshot(store, &baseline).await.expect("publish");
            queue(
                store,
                &request((location, publication.snapshot_id), 1, 0, &["orders"]),
            )
            .await;
            let lease = acquire_lease(store, (Uuid::now_v7(), None))
                .await
                .expect("acquire")
                .expect("leader");
            let holder = hold_lease(store, &lease);
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let identity = (claim.request.run_id, claim.claim_id);
            change_run::<SqlRunHost>(
                store,
                RunAuthority::Scheduler(&lease),
                &RunChangeRequest {
                    event_id: Uuid::now_v7(),
                    run_id: identity.0,
                    claim_id: Some(identity.1),
                    change: RunChange::Launched { container_id: None },
                },
            )
            .await
            .expect("record process launch");
            let token = issue_token(
                store,
                &AuditContext {
                    actor: "test-admin".into(),
                    granting_role: "admin".into(),
                    request_id: Uuid::now_v7(),
                    ip_address: None,
                },
                CredentialScope::Run {
                    run_id: identity.0,
                    claim_id: identity.1,
                },
                Utc::now() + chrono::Duration::hours(1),
            )
            .await
            .expect("worker token");
            let api = start_api(store).await;
            let newer = newer_server(&api.url, (test_case.edit, test_case.busy_then_older)).await;
            let worker =
                connect_worker(&newer.url, &token.bearer, identity).expect("worker client");

            let started = start_worker(&worker, &baseline).await;
            let runs = list_runs(store, (location, "development"), 10)
                .await
                .expect("runs")
                .runs;
            let refused_again: Option<String> = worker
                .report(
                    Uuid::now_v7(),
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: "refused again".into(),
                        reason_code: Some(RunReasonCode::WorkerStartFailed),
                        exit_code: None,
                        help: None,
                    },
                )
                .await
                .err()
                .map(|error| error.to_string());

            let expected_reason: Option<String> = test_case
                .expected_unreadable
                .map(|unreadable| refusal(&baseline.sqb_version, unreadable));
            let expected_code: Option<RunReasonCode> = (test_case.expected_unreadable.is_some()
                && !test_case.busy_then_older)
                .then_some(RunReasonCode::WorkerStartFailed);
            assert_eq!(
                (
                    started.as_ref().err().map(ToString::to_string),
                    (runs[0].status, runs[0].status_reason.clone()),
                    runs[0].reason_code,
                    refused_again.is_some_and(|text| text.contains(
                        "upgrade the server before its snapshot_files: API refused the request with HTTP 422"
                    ) && text.contains("unknown field `reason_code`")),
                ),
                (
                    expected_reason.clone(),
                    (test_case.expected_status, expected_reason),
                    expected_code,
                    test_case.busy_then_older,
                ),
                "{}",
                test_case.description
            );
            drop(started);
            stop_api(newer).await;
            stop_api(api).await;
            holder.abort();
            close_test_store(fixture).await;
        });
    }
}
