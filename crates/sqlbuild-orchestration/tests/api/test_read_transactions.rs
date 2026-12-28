//! Person reads never queue behind writers, never use a revoked role, never answer without their audit record, and check and read in one read transaction; the location reader's reads take no writer turn.

use crate::authorization::models::Action;
use crate::declarations::models::TriggerRecord;
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{StatusCode, header};
use serde_json::Value;
use uuid::Uuid;

use dagnet_server::acknowledgements::main::list_person_acknowledgements::list_person_acknowledgements;
use dagnet_server::api::models::{ApiAuthentication, HumanLogin};

use crate::api::tests::denials_helpers::audited_scope;
use crate::api::tests::helpers::{begun, start_api_with_authentication, stop_api};
use crate::api::tests::test_types::{
    LocationReadTransactionsTestCase, ReadTransactionTestCase, RecordedTransactionsTestCase,
};
use crate::authorization::tests::location_helpers::create_location;
use crate::authorization::tests::role_helpers::{assign, credentials, role_fixture};
use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::person_reads::read_person_plan::read_person_plan;
use crate::platform::main::work::read_republish::read_republish;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use crate::run_output::tests::helpers::{
    batch, claimed_run, output_store, page_query, reader, segment,
};
use crate::run_output::tests::test_types::PageStart;
use crate::runs::tests::helpers::snapshot;
use crate::sensors::models::SensorDefinition;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::warehouse_metadata::main::location_reads::{
    read_compatibility_views::read_compatibility_views, read_preview_copy::read_preview_copy,
    read_statistics_due::read_statistics_due, read_sync_due::read_sync_due,
    read_watermark::read_watermark,
};
use crate::warehouse_metadata::models::{
    CompatibilityViewsRead, PreviewCopyRead, StatisticsDueRead, WarehouseHistoryKind,
    WarehouseStateLocation, WarehouseSyncDueRead, WarehouseWatermarkRead,
};
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::RoleAssignmentRequest;
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::run_output::constants::SEGMENT_BATCH;
use dagnet_server::run_output::main::count_person_output_matches::count_person_output_matches;
use dagnet_server::run_output::main::download_person_output::download_person_output;
use dagnet_server::run_output::main::publish_output_batch::publish_output_batch;
use dagnet_server::run_output::main::read_person_output_page::read_person_output_page;
use dagnet_server::run_output::main::search_person_output::search_person_output;
use dagnet_server::run_output::models::{
    OutputDownloadQuery, OutputMatchesQuery, OutputSearchQuery, OutputStream,
};
use dagnet_server::sensors::main::read_person_sensor::read_person_sensor;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::TransactionMode::{Read, Write};

#[test]
fn given_person_reads_when_roles_change_audits_fail_or_a_writer_holds_the_store_then_reads_stay_authorized_audited_and_unqueued()
 {
    let test_cases = [
        ReadTransactionTestCase {
            description: "SQLite read transactions",
            backend: Backend::Sqlite,
            expected_refused: StatusCode::FORBIDDEN,
            expected_unaudited: StatusCode::INTERNAL_SERVER_ERROR,
            expected_answered: StatusCode::OK,
        },
        ReadTransactionTestCase {
            description: "PostgreSQL read transactions",
            backend: Backend::Postgres,
            expected_refused: StatusCode::FORBIDDEN,
            expected_unaudited: StatusCode::INTERNAL_SERVER_ERROR,
            expected_answered: StatusCode::OK,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut orders = snapshot(roles.location_id);
            orders.generation = 2;
            publish_snapshot(store, &orders)
                .await
                .expect("orders snapshot");
            let api = start_api_with_authentication(
                store,
                ApiAuthentication {
                    login: HumanLogin::Password("https://control.example.com".into()),
                    ..ApiAuthentication::default()
                },
            )
            .await;
            let client = client_builder().build().expect("HTTP client");
            let runs = format!(
                "{}/api/control/locations/{}/targets/development/runs",
                api.url, roles.location_id
            );
            let read = |bearer: &str| {
                client
                    .get(&runs)
                    .header(header::HOST, "control.example.com")
                    .header(header::COOKIE, format!("__Host-sqb-session={bearer}"))
                    .send()
            };
            let viewer = |revoke| RoleAssignmentRequest {
                principal_id: roles.member_id,
                role: BuiltinRole::Viewer.into(),
                location_id: Some(roles.location_id),
                target: None,
                revoke,
            };

            // The member's own role covers one node, so listing the target is refused and audited.
            let refused = read(&roles.member.bearer).await.expect("refused read");
            assert_eq!(
                refused.status(),
                test_case.expected_refused,
                "{}",
                test_case.description
            );

            // A denial whose audit record cannot be written is still never an answer with data.
            let fault = TransactionFault {
                description: "denial requires durable audit",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "WHEN NEW.action='authorization.denied'",
                sqlite_body: "SELECT RAISE(ABORT, 'synthetic denial audit failure')",
                postgres_body: "RAISE EXCEPTION 'synthetic denial audit failure'",
            };
            install_fault(store, &fault).await;
            let unaudited = read(&roles.member.bearer).await.expect("unaudited denial");
            assert_eq!(
                unaudited.status(),
                test_case.expected_unaudited,
                "{}: a denial without its audit record fails",
                test_case.description
            );
            assert!(
                unaudited.json::<Value>().await.expect("error body")["error"].is_string(),
                "{}: and carries no runs",
                test_case.description
            );
            remove_fault(store, &fault).await;

            // An allowed audited read answers only once its record is written; when it can't be, the SQL never leaves.
            let sql = |bearer: &str| {
                client
                    .get(format!(
                        "{}/api/control/locations/{}/targets/development/nodes/orders/sql",
                        api.url, roles.location_id
                    ))
                    .header(header::HOST, "control.example.com")
                    .header(header::COOKIE, format!("__Host-sqb-session={bearer}"))
                    .send()
            };
            let audited = sql(&roles.administrator.bearer)
                .await
                .expect("audited read");
            assert_eq!(
                audited.status(),
                test_case.expected_answered,
                "{}",
                test_case.description
            );
            assert!(audited.text().await.expect("SQL").contains("select 1"));
            let sql_fault = TransactionFault {
                description: "SQL read requires durable audit",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "WHEN NEW.action='sql.read'",
                sqlite_body: "SELECT RAISE(ABORT, 'synthetic SQL audit failure')",
                postgres_body: "RAISE EXCEPTION 'synthetic SQL audit failure'",
            };
            install_fault(store, &sql_fault).await;
            let unaudited = sql(&roles.administrator.bearer)
                .await
                .expect("unaudited read");
            assert_eq!(
                unaudited.status(),
                test_case.expected_unaudited,
                "{}: an audited read without its record fails",
                test_case.description
            );
            assert!(
                !unaudited
                    .text()
                    .await
                    .expect("error body")
                    .contains("select 1"),
                "{}: and discloses no SQL",
                test_case.description
            );
            remove_fault(store, &sql_fault).await;

            // A role granted then revoked between two requests: the second is refused.
            assign(store, (&roles.context, &roles.administrator), viewer(false)).await;
            let granted = read(&roles.member.bearer).await.expect("granted read");
            assert_eq!(
                granted.status(),
                test_case.expected_answered,
                "{}",
                test_case.description
            );
            assign(store, (&roles.context, &roles.administrator), viewer(true)).await;
            let revoked = read(&roles.member.bearer).await.expect("revoked read");
            assert_eq!(
                revoked.status(),
                test_case.expected_refused,
                "{}: a revoked role is never used for a later read",
                test_case.description
            );

            // A read is answered while a writer holds the store, before that writer commits: reads
            // take no turn behind writers. The bound only stops a queued read from hanging the test.
            let writer = begin(store, TransactionMode::Write).await.expect("writer");
            let during =
                tokio::time::timeout(Duration::from_secs(20), read(&roles.administrator.bearer))
                    .await
                    .unwrap_or_else(|_| {
                        panic!(
                            "{}: the read queued behind the writer",
                            test_case.description
                        )
                    })
                    .expect("read beside a writer");
            assert_eq!(
                during.status(),
                test_case.expected_answered,
                "{}",
                test_case.description
            );
            // Subscribing to the change feed is a read too: its check answers beside the writer.
            let subscribed = tokio::time::timeout(
                Duration::from_secs(20),
                client
                    .get(format!(
                        "{}/api/control/locations/{}/targets/development/changes",
                        api.url, roles.location_id
                    ))
                    .header(header::HOST, "control.example.com")
                    .header(
                        header::COOKIE,
                        format!("__Host-sqb-session={}", roles.administrator.bearer),
                    )
                    .send(),
            )
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "{}: the change feed's check queued behind the writer",
                    test_case.description
                )
            })
            .expect("subscribe beside a writer");
            assert_eq!(
                subscribed.status(),
                StatusCode::OK,
                "{}",
                test_case.description
            );
            drop(subscribed);
            commit(writer).await.expect("writer commits after the read");

            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_person_reads_when_recording_their_transactions_then_each_checks_and_reads_in_one_read_transaction_and_writes_only_its_audit_record()
 {
    let test_cases = [
        RecordedTransactionsTestCase {
            description: "SQLite one read per check",
            backend: Backend::Sqlite,
            expected_audited_read: [Read, Write],
            expected_download: [Read, Write, Read],
            expected_plain_read: [Read],
        },
        RecordedTransactionsTestCase {
            description: "PostgreSQL one read per check",
            backend: Backend::Postgres,
            expected_audited_read: [Read, Write],
            expected_download: [Read, Write, Read],
            expected_plain_read: [Read],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;

            // A run's output: a page, a search and a download read it in the transaction that
            // authorized them; the audit record is the only write. A download's next batch is
            // authorized again in the read that finds nothing more.
            let folder = tempfile::tempdir().expect("output folder");
            let output = output_store(store, folder.path(), None);
            let (location, claim) = claimed_run(store).await;
            let worker = (claim.request.run_id, claim.claim_id);
            let printed = "loading orders\nloaded 4 orders\n";
            publish_output_batch::<crate::api::models::ServerFacts>(
                store,
                &output,
                worker,
                batch(
                    0,
                    vec![segment(Some("model:orders"), OutputStream::Stdout, printed)],
                ),
            )
            .await
            .expect("batch");
            let (context, admin) = reader(store).await;
            let person = (
                (&context, admin),
                (location, "development", claim.request.run_id),
                DefaultRole::None,
            );
            let page_start = || PageStart {
                from: Some(1),
                before: None,
                tail: false,
            };
            // An audited page whose record cannot be written answers nothing; pages are audited once a
            // window, so this comes before the first page is audited.
            let fault = TransactionFault {
                description: "output page requires durable audit",
                table: "sqb_security_audit",
                operation: "INSERT",
                condition: "WHEN NEW.action='output.page'",
                sqlite_body: "SELECT RAISE(ABORT, 'synthetic output audit failure')",
                postgres_body: "RAISE EXCEPTION 'synthetic output audit failure'",
            };
            install_fault(store, &fault).await;
            let other = (
                (&context, admin),
                (location, "development", claim.request.run_id),
                DefaultRole::None,
            );
            let unaudited = read_person_output_page::<crate::authorization::models::Action>(
                store,
                &output,
                other,
                &page_query((None, None), page_start(), (100, false, None)),
            )
            .await;
            assert!(
                unaudited.is_err(),
                "{}: no page without its audit record",
                test_case.description
            );
            remove_fault(store, &fault).await;

            let query = page_query(
                (Some("model:orders"), None),
                page_start(),
                (100, false, None),
            );
            let (page, modes) = begun(read_person_output_page::<
                crate::authorization::models::Action,
            >(store, &output, person, &query))
            .await;
            let page = page.expect("page").expect("run");
            assert_eq!(
                page.rows.len(),
                2,
                "{}: the page holds the printed lines",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_audited_read,
                "{}: a page reads once, then audits",
                test_case.description
            );

            let search = OutputSearchQuery {
                node: "model:orders".into(),
                stream: None,
                text: "LOADED".into(),
                from: None,
                direction: None,
            };
            let (found, modes) = begun(
                search_person_output::<crate::authorization::models::Action>(
                    store, &output, person, &search,
                ),
            )
            .await;
            assert_eq!(
                found.expect("search").expect("run").line,
                Some(2),
                "{}",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_audited_read,
                "{}: a search reads once, then audits",
                test_case.description
            );

            let matches = OutputMatchesQuery {
                node: "model:orders".into(),
                stream: None,
                text: "LOADED".into(),
                from: None,
            };
            let (counted, modes) = begun(count_person_output_matches::<
                crate::authorization::models::Action,
            >(store, &output, person, &matches))
            .await;
            assert_eq!(
                counted.expect("count").expect("run").count,
                1,
                "{}",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_audited_read,
                "{}: a count reads once, then audits",
                test_case.description
            );

            let download = OutputDownloadQuery {
                node: "model:orders".into(),
                stream: None,
            };
            let (text, modes) = begun(async {
                download_person_output::<crate::authorization::models::Action>(
                    store, &output, person, &download,
                )
                .await
                .expect("download")
                .expect("run")
                .map(|part| part.expect("batch"))
                .collect::<Vec<String>>()
                .await
                .concat()
            })
            .await;
            assert_eq!(
                text, printed,
                "{}: the download is the whole output",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_download,
                "{}: the first batch in the audited read, the next authorized in its own",
                test_case.description
            );

            // A download longer than one batch whose reader loses their role after the first: the
            // next batch is refused, its denial is on record, and nothing follows it.
            for number in 1..=SEGMENT_BATCH {
                publish_output_batch::<crate::api::models::ServerFacts>(
                    store,
                    &output,
                    worker,
                    batch(
                        number as u64,
                        vec![segment(
                            Some("model:orders"),
                            OutputStream::Stdout,
                            &format!("order {number}\n"),
                        )],
                    ),
                )
                .await
                .expect("batch");
            }
            let member = create_principal(store, &context, "support-person")
                .await
                .expect("member");
            let administrator = |revoke| RoleAssignmentRequest {
                principal_id: member,
                role: BuiltinRole::Admin.into(),
                location_id: None,
                target: None,
                revoke,
            };
            assert!(
                assign_builtin_role::<Action>(store, (&context, admin), &administrator(false))
                    .await
                    .expect("grant")
            );
            let member_context = AuditContext {
                actor: "support-person".into(),
                ..context.clone()
            };
            let downloading = (
                (&member_context, member),
                (location, "development", claim.request.run_id),
                DefaultRole::None,
            );
            let mut parts = Box::pin(
                download_person_output::<crate::authorization::models::Action>(
                    store,
                    &output,
                    downloading,
                    &download,
                )
                .await
                .expect("download")
                .expect("run"),
            );
            let first = parts.next().await.expect("a first batch").expect("first");
            assert!(
                first.starts_with(printed),
                "{}: the first batch was read while the role held",
                test_case.description
            );
            assert!(
                assign_builtin_role::<Action>(store, (&context, admin), &administrator(true))
                    .await
                    .expect("revoke")
            );
            let refused = parts.next().await.expect("the next batch's answer");
            let Err(ControlError::Denied { decision_id, .. }) = refused else {
                panic!(
                    "{}: the next batch is refused, not {refused:?}",
                    test_case.description
                );
            };
            assert_ne!(
                audited_scope(store, decision_id).await,
                Value::Null,
                "{}: the refusal is on record",
                test_case.description
            );
            assert!(
                parts.next().await.is_none(),
                "{}: nothing follows a refusal",
                test_case.description
            );

            close_test_store(fixture).await;

            // A target's sensor, plan, republish and acknowledgements: each one read transaction.
            let Some(fixture) = open_test_store(test_case.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let roles = role_fixture(store).await;
            let mut sensors = crate::sensors::tests::helpers::snapshot(roles.location_id);
            sensors.generation = 2;
            publish_snapshot(store, &sensors).await.expect("publish");
            let trigger = list_triggers::<TriggerRecord>(store, roles.location_id, "development")
                .await
                .expect("triggers")
                .remove(0);
            let administrator = (&roles.context, credentials(&roles.administrator));
            let scope = (roles.location_id, "development");
            let (sensor, modes) = begun(read_person_sensor::<Action, SensorDefinition>(
                store,
                administrator,
                (scope, (trigger.trigger_id, 10)),
                DefaultRole::None,
            ))
            .await;
            assert!(
                sensor.expect("sensor read").is_some(),
                "{}",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_plain_read,
                "{}: a sensor decides evidence in the read it shows",
                test_case.description
            );

            let unknown = (roles.location_id, "development", Uuid::now_v7());
            let (plan, modes) = begun(read_person_plan(store, administrator, unknown)).await;
            assert!(
                plan.expect("plan read").is_none(),
                "{}",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_plain_read,
                "{}: a plan read",
                test_case.description
            );

            let (republish, modes) = begun(read_republish(
                store,
                (&roles.context, Some(credentials(&roles.administrator))),
                unknown,
                0,
            ))
            .await;
            assert!(
                republish.expect("republish read").is_none(),
                "{}",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_plain_read,
                "{}: a republish look authorizes in its read",
                test_case.description
            );

            let (acks, modes) = begun(list_person_acknowledgements::<
                crate::authorization::models::Action,
            >(store, administrator, scope, DefaultRole::None))
            .await;
            assert!(
                acks.expect("acknowledgements").is_empty(),
                "{}",
                test_case.description
            );
            assert_eq!(
                modes, test_case.expected_plain_read,
                "{}: an acknowledgement listing",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_location_reads_when_recording_their_transactions_then_none_takes_a_writer_turn_and_a_stale_reader_is_still_fenced()
 {
    let test_cases = [
        LocationReadTransactionsTestCase {
            description: "SQLite location reads",
            backend: Backend::Sqlite,
            expected_writer_turns: 0,
        },
        LocationReadTransactionsTestCase {
            description: "PostgreSQL location reads",
            backend: Backend::Postgres,
            expected_writer_turns: 0,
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
            publish_snapshot(store, &snapshot(location))
                .await
                .expect("orders snapshot");
            let session_id = Uuid::now_v7();
            report_location_health(
                store,
                location,
                &LocationHealthReport {
                    event_id: Uuid::now_v7(),
                    session_id,
                    target: "development".into(),
                    health: LocationHealth::Heartbeat {},
                },
            )
            .await
            .expect("reader");
            let scope = (location, "development");
            let namespace = WarehouseStateLocation {
                database: None,
                schema: "main".into(),
            };

            for generation in [1, 2] {
                let watermark = WarehouseWatermarkRead {
                    session_id,
                    generation,
                    location: namespace.clone(),
                    kind: WarehouseHistoryKind::NodeResults,
                };
                let (read, modes) = begun(read_watermark(store, scope, &watermark)).await;
                let sync_due = WarehouseSyncDueRead {
                    session_id,
                    generation,
                };
                let (due, due_modes) = begun(read_sync_due(store, scope, (&sync_due, 1))).await;
                let statistics_due = StatisticsDueRead {
                    session_id,
                    generation,
                    location: namespace.clone(),
                    after: None,
                    limit: 100,
                };
                let (statistics, statistics_modes) =
                    begun(read_statistics_due(store, scope, &statistics_due)).await;
                let preview = PreviewCopyRead {
                    session_id,
                    generation,
                    consumption: true,
                    known_version: None,
                    migrations: true,
                };
                let (copy, copy_modes) = begun(read_preview_copy(store, scope, &preview)).await;
                let compatibility = CompatibilityViewsRead {
                    session_id,
                    generation,
                    location: namespace.clone(),
                };
                let (views, views_modes) =
                    begun(read_compatibility_views(store, scope, &compatibility)).await;
                for (name, modes) in [
                    ("watermark", modes),
                    ("sync due", due_modes),
                    ("statistics due", statistics_modes),
                    ("preview copy", copy_modes),
                    ("compatibility views", views_modes),
                ] {
                    assert_eq!(
                        (
                            modes.first().copied(),
                            modes.iter().filter(|mode| **mode != Read).count()
                        ),
                        (Some(Read), test_case.expected_writer_turns),
                        "{}: a {name} read at generation {generation} takes only read turns, not {modes:?}",
                        test_case.description
                    );
                }
                let answered = [
                    read.map(|_| ()),
                    due.map(|_| ()),
                    statistics.map(|_| ()),
                    copy.map(|_| ()),
                    views.map(|_| ()),
                ];
                for result in answered {
                    assert_eq!(
                        (
                            result.is_ok(),
                            matches!(result, Err(ControlError::Fenced(_)))
                        ),
                        (generation == 1, generation != 1),
                        "{}: the current reader is answered and a reader of a generation never published is fenced, not {result:?} at generation {generation}",
                        test_case.description
                    );
                }
            }
            close_test_store(fixture).await;
        });
    }
}
