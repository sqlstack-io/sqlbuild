//! Numbered control-store migrations: baseline upgrades, table rebuilds, refusals and the dry run.

use crate::control_store::tests::schema::helpers::RELEASED_COMPONENTS;
use crate::control_store::tests::schema::helpers::{
    BASELINE_ROWS, POPULATED_TABLES, POSTGRES_STORE, SQLITE_STORE, component_rows,
    create_unversioned_baseline, execute, migration_names, query_items, rebuilt_runs_table,
    recorded_version, schema_shape, service_account_key, table_rows, without_added_columns,
    without_moved_columns,
};
use crate::control_store::tests::schema::test_types::{
    BaselineUpgradeTestCase, BrokenMigrationTestCase, DeliveredDecisionsIndexTestCase,
    LiveWorkUpgradeTestCase, MigrationFilesTestCase, MigrationRefusalTestCase,
    PinnedChecksumTestCase, RewriteHistoryUpgradeTestCase, ServiceAccountUpgradeTestCase,
    ShippedMigrationFilesTestCase, SourceAccessTestCase, StoreMigrationPlanTestCase,
    TableRebuildTestCase,
};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::runs::tests::helpers::{json_column, rows};
use crate::store_migrations::_helpers::migration::COMPONENTS;
use crate::store_migrations::_helpers::migration::MIGRATIONS;
use crate::store_migrations::_helpers::migration::SQLBUILD_MIGRATIONS;
use crate::store_migrations::_helpers::migration::sqlbuild_schema;
use crate::store_migrations::constants::BASELINE_VERSION;
use crate::store_migrations::constants::SQLBUILD_CONCURRENT_INDEXES;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::store_migrations::main::plan_store_migration::plan_store_migration;
use dagnet_auth::credentials::main::service_keys::authenticate_service_key::authenticate_service_key;
use dagnet_auth::credentials::models::ServiceKeyCheck;
use dagnet_server::runs::main::recall_delivery::delivered_scheduler_events::delivered_scheduler_events;
use dagnet_store::migrations::constants::HISTORY_COMPLETE;
use dagnet_store::migrations::main::migrate::migrate;
use dagnet_store::migrations::models::{Component, Migration, MigrationPlan, StorePlan};
use dagnet_store::migrations::testing::current_version;
use dagnet_store::migrations::testing::migration_file_mismatches;
use dagnet_store::migrations::testing::migration_plan;
use dagnet_store::migrations::testing::{component_digest, component_version};
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::Parameter;
use serde_json::json;

const SKIPPED_RUN: &str = "INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, kind, \
    origin, root_run_id, parent_run_id, requested_by, selection_json, request_json, \
    write_set_digest, status, queued_at, node_counts_json, last_event_storage_id) VALUES \
    ('018f0000-0000-7000-8000-000000000008', '018f0000-0000-7000-8000-000000000001', 'prod', \
    '018f0000-0000-7000-8000-000000000002', 'job', 'manual', \
    '018f0000-0000-7000-8000-000000000007', '018f0000-0000-7000-8000-000000000007', 'admin', \
    '[]', '{}', 'digest-2', 'skipped', '2026-11-02T10:00:00Z', '{}', 13)";

/// Each SQLite component's checksum by version: append one with each of its migrations and never edit one.
const SQLITE_CHECKSUMS: &[(&str, i64, &str)] = &[
    (
        "core",
        34,
        "b89c6dad0a99f3fad6d58a0776ac6c0abb7826b6fb6399ed59bb1291c2156301",
    ),
    (
        "core",
        35,
        "846d1631a5c24d073873b38babbd1749744fe25559bdff0eafba8c09b13869fc",
    ),
    (
        "core",
        36,
        "e33ed21e80a6cf6d4fdfd4ceae758c5a74f2a0c70e2211ce3ae469cd4489e2d3",
    ),
    (
        "core",
        37,
        "8408f8301b39b63bb5ace0b28b95ba0475ad0798a771fc621442fc96e90ed05c",
    ),
    (
        "core",
        38,
        "d57d78aa0a4f8aa8e8ca5aa7d3247cb2ca1e1477c56111f0fe13fdb012cf17f9",
    ),
    (
        "core",
        39,
        "7d8f63a63171ad88576f23a6a25b8ecea996bef7b8fa14b9a1b63cd67a5a1d88",
    ),
    (
        "core",
        40,
        "c596acef394638e0005887a38e245929dd44103be6a657a426cea84ad5b921d2",
    ),
    (
        "core",
        41,
        "a41800452f001f87ad533dda43db4ccda7406c13c7ca9d02c74fb82e62bd5064",
    ),
    (
        "core",
        42,
        "74bc97410d055b641e2ccd2e88362463fac1c399bc45bbf3520d0d3d5ead311d",
    ),
    (
        "core",
        43,
        "ff14dab4e109f795f48da7d6c53cd62caf26def9c8d066c4c647364b27b98a17",
    ),
    (
        "publications",
        36,
        "bd6bac2be2782622bf5dc804c7882adba318b2fb6da0e2c87f37bed7af26fc77",
    ),
    (
        "publications",
        37,
        "dadc6f838e596a3005ff9e25287d4e19156b4e81c091d2d18d7183da2b2c3dd2",
    ),
    (
        "sqlbuild",
        34,
        "00c4a5cd5044988b1e35bd1ff146bf8f42c0e3c8ea86eb08d52717fd50bf2506",
    ),
    (
        "sqlbuild",
        35,
        "735fdaea3ad204b2bf057ec04ec2896afc3a8889c5ab35b2888f00285978d5ac",
    ),
    (
        "sqlbuild",
        36,
        "62b5c6bad15feddbd53d34070fb2c9141c6a0b93a9c782730a35aa797ef4dfcc",
    ),
    (
        "sqlbuild",
        37,
        "a429838a27450c919b67fa711970b4b4350360f01a355adeaa645c4d21e91693",
    ),
];

/// Each PostgreSQL component's checksum by version: append one with each of its migrations and never edit one.
const POSTGRES_CHECKSUMS: &[(&str, i64, &str)] = &[
    (
        "core",
        34,
        "b89c6dad0a99f3fad6d58a0776ac6c0abb7826b6fb6399ed59bb1291c2156301",
    ),
    (
        "core",
        35,
        "846d1631a5c24d073873b38babbd1749744fe25559bdff0eafba8c09b13869fc",
    ),
    (
        "core",
        36,
        "e33ed21e80a6cf6d4fdfd4ceae758c5a74f2a0c70e2211ce3ae469cd4489e2d3",
    ),
    (
        "core",
        37,
        "8408f8301b39b63bb5ace0b28b95ba0475ad0798a771fc621442fc96e90ed05c",
    ),
    (
        "core",
        38,
        "d57d78aa0a4f8aa8e8ca5aa7d3247cb2ca1e1477c56111f0fe13fdb012cf17f9",
    ),
    (
        "core",
        39,
        "7d8f63a63171ad88576f23a6a25b8ecea996bef7b8fa14b9a1b63cd67a5a1d88",
    ),
    (
        "core",
        40,
        "c596acef394638e0005887a38e245929dd44103be6a657a426cea84ad5b921d2",
    ),
    (
        "core",
        41,
        "a41800452f001f87ad533dda43db4ccda7406c13c7ca9d02c74fb82e62bd5064",
    ),
    (
        "core",
        42,
        "74bc97410d055b641e2ccd2e88362463fac1c399bc45bbf3520d0d3d5ead311d",
    ),
    (
        "core",
        43,
        "ff14dab4e109f795f48da7d6c53cd62caf26def9c8d066c4c647364b27b98a17",
    ),
    (
        "publications",
        36,
        "bd6bac2be2782622bf5dc804c7882adba318b2fb6da0e2c87f37bed7af26fc77",
    ),
    (
        "publications",
        37,
        "dadc6f838e596a3005ff9e25287d4e19156b4e81c091d2d18d7183da2b2c3dd2",
    ),
    (
        "sqlbuild",
        34,
        "40038efc0f7b414b551e8984b12d3368f8d3c7fc72552fed2122083d35ca493c",
    ),
    (
        "sqlbuild",
        35,
        "c6710124abfa33e524f6838ca08eb6470cd93943a3dfc936fb8af5aeeb0003c4",
    ),
    (
        "sqlbuild",
        36,
        "42885051a38a93c402e6b0e085ace6a937b2d5e93ebbfc10ccb13610b63c7768",
    ),
    (
        "sqlbuild",
        37,
        "63d66feedeaf03c91137e2079a54468f01f5f8a67c84b4e6af421e5c5a2552e3",
    ),
];
/// A version 1 store mid-run: a child run holding a concurrency slot, a jobs document and an audit result.
const VERSION_1_LIVE_WORK: &str = "ALTER TABLE sqb_schema_version ADD COLUMN version BIGINT; \
    UPDATE sqb_schema_version SET version = 1; \
    INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, kind, origin, job_key, \
    parent_run_id, root_run_id, requested_by, selection_json, request_json, write_set_digest, status, \
    queued_at, node_counts_json, last_event_storage_id) VALUES \
    ('018f0000-0000-7000-8000-000000000009', '018f0000-0000-7000-8000-000000000001', 'prod', \
    '018f0000-0000-7000-8000-000000000002', 'job', 'manual', 'daily_orders', \
    '018f0000-0000-7000-8000-000000000007', '018f0000-0000-7000-8000-000000000007', 'admin', '[]', \
    '{}', 'digest-3', 'running', '2026-11-01T11:00:00Z', '{}', 14); \
    INSERT INTO sqb_concurrency_slots (group_key, slot, run_id) VALUES \
    ('orders', 1, '018f0000-0000-7000-8000-000000000009'); \
    INSERT INTO sqb_documents (document_hash, body) VALUES ('document-1', ''); \
    INSERT INTO sqb_snapshot_documents (snapshot_id, kind, document_hash) VALUES \
    ('018f0000-0000-7000-8000-000000000002', 'jobs', 'document-1'); \
    INSERT INTO sqb_warehouse_audit_results (event_id, location_id, target, observed_at, state_schema, \
    audit_name, outcome, record_json, received_at) VALUES ('018f0000-0000-7000-8000-00000000000a', \
    '018f0000-0000-7000-8000-000000000001', 'prod', '2026-11-01T10:03:00Z', 'analytics', \
    'orders_present', 'error', '{}', '2026-11-01T10:04:00Z')";
/// Writes version 2 allows: a skipped run, a second slot for one run and a connection document.
const VERSION_2_WRITES: &str = "INSERT INTO sqb_concurrency_slots (group_key, slot, run_id) VALUES \
    ('orders', 2, '018f0000-0000-7000-8000-000000000009'); \
    INSERT INTO sqb_snapshot_documents (snapshot_id, kind, document_hash) VALUES \
    ('018f0000-0000-7000-8000-000000000002', 'connection', 'document-1')";
const RUNS_AFTER_UPGRADE: &str = "SELECT CAST(run_id AS TEXT) || ' ' || status || ' ' \
    || CAST(ignored_audit_failures AS TEXT) AS item FROM sqb_runs ORDER BY run_id";
const AUDITS_AFTER_UPGRADE: &str = "SELECT audit_name || CASE WHEN ignored THEN ' ignored' ELSE ' counted' END \
    AS item FROM sqb_warehouse_audit_results UNION ALL SELECT 'view rows ' || CAST(COUNT(ignored) AS TEXT) \
    FROM audit_results";
const JOINED_REFERENCES: &str = "SELECT 'run nodes ' || CAST(COUNT(*) AS TEXT) AS item FROM sqb_run_nodes \
    JOIN sqb_runs USING (run_id) UNION ALL SELECT 'slots ' || CAST(COUNT(*) AS TEXT) \
    FROM sqb_concurrency_slots JOIN sqb_runs USING (run_id) UNION ALL SELECT 'child runs ' \
    || CAST(COUNT(*) AS TEXT) FROM sqb_runs child JOIN sqb_runs parent ON parent.run_id = child.parent_run_id \
    UNION ALL SELECT 'documents ' || CAST(COUNT(*) AS TEXT) FROM sqb_snapshot_documents \
    JOIN sqb_documents USING (document_hash) UNION ALL SELECT 'runs ' || CAST(COUNT(*) AS TEXT) FROM sqb_runs";
const DANGLING_RUN_NODE: &str = "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes) \
    VALUES ('018f0000-0000-7000-8000-0000000000ff', 'model.ghost', 'success', TRUE)";
const WIDEN_RUN_STATUS_POSTGRES: &str = "ALTER TABLE sqb_runs DROP CONSTRAINT sqb_runs_status_check; \
    ALTER TABLE sqb_runs ADD CONSTRAINT sqb_runs_status_check CHECK (status IN ('queued', \
    'launched', 'running', 'unresponsive', 'success', 'warn', 'partial', 'failed', 'cancelled', \
    'skipped'))";

#[test]
fn given_postgres_source_grants_when_migrating_then_the_view_keeps_exactly_the_same_access() {
    let test_cases = [
        SourceAccessTestCase {
            description: "direct grants, including column grants and a denied role",
            setup: "",
            expected_command: None,
        },
        SourceAccessTestCase {
            description: "the source owner cannot read snapshot nodes",
            setup: "REVOKE SELECT ON sqb_snapshot_nodes FROM {schema}_owner",
            expected_command: Some(
                "GRANT SELECT ON {schema}.sqb_snapshot_nodes TO {schema}_owner;",
            ),
        },
        SourceAccessTestCase {
            description: "a reader delegated a column grant",
            setup: "SET LOCAL ROLE {schema}_reader; GRANT SELECT (kind) ON sqb_snapshot_sources TO {schema}_writer; RESET ROLE",
            expected_command: Some(
                "SET ROLE {schema}_reader; REVOKE SELECT (kind) ON {schema}.sqb_snapshot_sources FROM {schema}_writer RESTRICT; RESET ROLE;",
            ),
        },
    ];
    for test_case in test_cases {
        run(async {
            let dialect = &POSTGRES_STORE;
            let Some(fixture) = open_test_store(dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            create_unversioned_baseline(store, dialect, dialect.baseline_checksum).await;
            let position = MIGRATIONS
                .iter()
                .position(|m| m.name == "shared_sources")
                .expect("source migration");
            migrate(
                store,
                &sqlbuild_schema(&MIGRATIONS[..position], &RELEASED_COMPONENTS),
            )
            .await
            .expect("previous schema");
            let (_, schema) = fixture.postgres.as_ref().expect("PostgreSQL");
            let owner = format!("{schema}_owner");
            let writer = format!("{schema}_writer");
            let reader = format!("{schema}_reader");
            let denied = format!("{schema}_denied");
            execute(store, &format!("CREATE ROLE {owner}; CREATE ROLE {writer}; CREATE ROLE {reader}; CREATE ROLE {denied};
                GRANT USAGE, CREATE ON SCHEMA {schema} TO {owner}; GRANT USAGE ON SCHEMA {schema} TO {reader};
                GRANT SELECT ON sqb_snapshot_nodes TO {owner};
                ALTER TABLE sqb_snapshot_sources OWNER TO {owner};
                GRANT SELECT, INSERT, DELETE ON sqb_snapshot_sources TO {writer};
                GRANT SELECT (kind) ON sqb_snapshot_sources TO {reader} WITH GRANT OPTION;
                ALTER DEFAULT PRIVILEGES IN SCHEMA {schema} GRANT SELECT ON TABLES TO {denied}")).await;
            execute(store, &test_case.setup.replace("{schema}", schema)).await;
            let access = format!("SELECT 'owner ' || relowner::text AS item FROM pg_class WHERE oid='sqb_snapshot_sources'::regclass
                UNION ALL SELECT format('table %s %s %s %s', grantor, grantee, privilege_type, is_grantable)
                FROM pg_class c, aclexplode(c.relacl) WHERE c.oid='sqb_snapshot_sources'::regclass
                UNION ALL SELECT format('column %s %s %s %s %s', attname, grantor, grantee, privilege_type, is_grantable)
                FROM pg_attribute a, aclexplode(a.attacl) WHERE a.attrelid='sqb_snapshot_sources'::regclass
                UNION ALL SELECT 'denied ' || has_any_column_privilege('{denied}', 'sqb_snapshot_sources', 'SELECT')::text ORDER BY 1");
            let before = query_items(store, &access).await;
            let shape = schema_shape(store, dialect).await;
            let rows = without_moved_columns(table_rows(store, &POPULATED_TABLES).await);
            let version = recorded_version(store).await;
            let error = migrate_store(store)
                .await
                .err()
                .map(|e| e.to_string().replace(schema, "{schema}"));
            let command = error
                .as_deref()
                .map(|message| message.split_once("run: ").map_or(message, |(_, sql)| sql));
            let same_shape = schema_shape(store, dialect).await == shape;
            let same_version = recorded_version(store).await == version;
            let same_rows =
                without_added_columns(table_rows(store, &POPULATED_TABLES).await, &rows) == rows;
            let after = query_items(store, &access).await;
            execute(store, &format!("REASSIGN OWNED BY {owner} TO CURRENT_USER;
                DROP OWNED BY {owner}, {writer}, {reader}, {denied}; DROP ROLE {owner}, {writer}, {reader}, {denied}")).await;
            close_test_store(fixture).await;
            assert_eq!(
                command, test_case.expected_command,
                "{}",
                test_case.description
            );
            assert_eq!(
                (same_shape, same_version),
                (
                    test_case.expected_command.is_some(),
                    test_case.expected_command.is_some()
                ),
                "{}",
                test_case.description
            );
            assert!(
                same_rows && before.contains(&"denied false".to_owned()),
                "{}",
                test_case.description
            );
            assert_eq!(after, before, "{}", test_case.description);
        });
    }
}

#[test]
fn given_store_at_the_baseline_when_migrating_then_it_matches_a_new_store_and_keeps_its_rows() {
    let test_cases = [
        BaselineUpgradeTestCase {
            description: "SQLite store from a Linux or macOS release",
            dialect: &SQLITE_STORE,
            recorded_checksum: "228a951fe04d75eedcefdb44095afe652b178d9b2f32f3a5287c143877d39ce2",
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        BaselineUpgradeTestCase {
            description: "SQLite store from a Windows release, built from CRLF SQL",
            dialect: &SQLITE_STORE,
            recorded_checksum: "4cb5c0c4f392a2b3f4f2229e2ab8401870cd37b65346ada92cc70aa3ca2e0542",
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        BaselineUpgradeTestCase {
            description: "PostgreSQL store from a Linux or macOS release",
            dialect: &POSTGRES_STORE,
            recorded_checksum: "163045e32da43a8b0ddf17ea22f6dd41d1ff7bffe81836f3cbb35a8754915c3e",
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        BaselineUpgradeTestCase {
            description: "PostgreSQL store from a Windows release, built from CRLF SQL",
            dialect: &POSTGRES_STORE,
            recorded_checksum: "90758add355967a65ddfcf233b5e66893f92449e17c84e8f9bab42fb703917ab",
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
    ];
    for test_case in test_cases {
        run(async {
            let (Some(upgraded), Some(created)) = (
                open_test_store(test_case.dialect.backend).await,
                open_test_store(test_case.dialect.backend).await,
            ) else {
                return;
            };
            create_unversioned_baseline(
                &upgraded.store,
                test_case.dialect,
                test_case.recorded_checksum,
            )
            .await;
            let before =
                without_moved_columns(table_rows(&upgraded.store, &POPULATED_TABLES).await);

            migrate_store(&upgraded.store)
                .await
                .expect("upgrade the baseline store");
            migrate_store(&created.store).await.expect("create a store");

            assert_eq!(
                (
                    schema_shape(&upgraded.store, test_case.dialect).await,
                    without_added_columns(
                        table_rows(&upgraded.store, &POPULATED_TABLES).await,
                        &before
                    ),
                    recorded_version(&upgraded.store).await,
                ),
                (
                    schema_shape(&created.store, test_case.dialect).await,
                    before,
                    Some(test_case.expected_version),
                ),
                "{}: a schema change needs a numbered migration that brings the baseline to it, \
                 and upgrading keeps every row",
                test_case.description
            );
            close_test_store(upgraded).await;
            close_test_store(created).await;
        });
    }
}

#[test]
fn given_a_store_from_before_service_accounts_when_upgraded_then_it_matches_a_new_store_and_takes_keys()
 {
    let test_cases = [
        ServiceAccountUpgradeTestCase {
            description: "SQLite store from the version before service accounts",
            dialect: &SQLITE_STORE,
            versions_behind: 0,
            expected_objects_before: 0,
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        ServiceAccountUpgradeTestCase {
            description: "PostgreSQL store from the version before service accounts",
            dialect: &POSTGRES_STORE,
            versions_behind: 0,
            expected_objects_before: 0,
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        ServiceAccountUpgradeTestCase {
            description: "SQLite store from two versions earlier",
            dialect: &SQLITE_STORE,
            versions_behind: 2,
            expected_objects_before: 0,
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        ServiceAccountUpgradeTestCase {
            description: "PostgreSQL store from two versions earlier",
            dialect: &POSTGRES_STORE,
            versions_behind: 2,
            expected_objects_before: 0,
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
    ];
    for test_case in test_cases {
        run(async {
            let backend = test_case.dialect.backend;
            let upgraded = open_test_store(backend).await.expect("required backend");
            let created = open_test_store(backend).await.expect("required backend");
            let store = &upgraded.store;
            create_unversioned_baseline(
                store,
                test_case.dialect,
                test_case.dialect.baseline_checksum,
            )
            .await;
            let position = MIGRATIONS
                .iter()
                .position(|migration| migration.name == "service_accounts")
                .expect("the service accounts migration");
            migrate(
                store,
                &sqlbuild_schema(
                    &MIGRATIONS[..position - test_case.versions_behind],
                    &RELEASED_COMPONENTS,
                ),
            )
            .await
            .expect("a store from an older release");
            let objects_before = schema_shape(store, test_case.dialect)
                .await
                .into_iter()
                .filter(|item| item.contains("service_account"))
                .count();
            let before = without_moved_columns(table_rows(store, &POPULATED_TABLES).await);

            migrate_store(store).await.expect("upgrade the older store");
            let kept = without_added_columns(table_rows(store, &POPULATED_TABLES).await, &before);
            let key = service_account_key(store).await;
            migrate_store(store)
                .await
                .expect("open the upgraded store again");
            migrate_store(&created.store).await.expect("create a store");
            let check = authenticate_service_key(store, &key, chrono::Utc::now())
                .await
                .expect("check the key");

            assert_eq!(
                (
                    objects_before,
                    schema_shape(store, test_case.dialect).await,
                    kept,
                    recorded_version(store).await,
                    matches!(check, ServiceKeyCheck::Accepted(_)),
                ),
                (
                    test_case.expected_objects_before,
                    schema_shape(&created.store, test_case.dialect).await,
                    before,
                    Some(test_case.expected_version),
                    true,
                ),
                "{}: the migration adds what a new store has, keeps every row and takes keys",
                test_case.description
            );
            close_test_store(upgraded).await;
            close_test_store(created).await;
        });
    }
}

#[test]
fn given_a_version_1_store_with_live_work_when_migrating_then_rows_default_and_references_join() {
    let test_cases = [
        LiveWorkUpgradeTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            foreign_key_check: "SELECT \"table\" || ' ' || parent AS item FROM pragma_foreign_key_check",
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
        LiveWorkUpgradeTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            foreign_key_check: "SELECT 'enforced' AS item WHERE FALSE",
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS)),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            create_unversioned_baseline(
                store,
                test_case.dialect,
                test_case.dialect.baseline_checksum,
            )
            .await;
            execute(store, VERSION_1_LIVE_WORK).await;

            migrate_store(store)
                .await
                .expect("upgrade the version 1 store");
            execute(store, SKIPPED_RUN).await;
            execute(store, VERSION_2_WRITES).await;

            assert_eq!(
                (
                    recorded_version(store).await,
                    query_items(store, test_case.foreign_key_check).await,
                    query_items(store, RUNS_AFTER_UPGRADE).await,
                    query_items(store, AUDITS_AFTER_UPGRADE).await,
                    query_items(store, JOINED_REFERENCES).await,
                ),
                (
                    Some(test_case.expected_version),
                    Vec::<String>::new(),
                    vec![
                        "018f0000-0000-7000-8000-000000000007 success 0".to_owned(),
                        "018f0000-0000-7000-8000-000000000008 skipped 0".to_owned(),
                        "018f0000-0000-7000-8000-000000000009 running 0".to_owned(),
                    ],
                    vec![
                        "orders_present counted".to_owned(),
                        "view rows 0".to_owned()
                    ],
                    vec![
                        "run nodes 1".to_owned(),
                        "slots 2".to_owned(),
                        "child runs 2".to_owned(),
                        "documents 2".to_owned(),
                        "runs 3".to_owned(),
                    ],
                ),
                "{}: version, broken references, runs, audit results and joined references",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_migration_rebuilding_a_referenced_table_when_migrating_then_rows_and_references_survive()
{
    let test_cases = [
        TableRebuildTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_runs: 2,
            expected_version: 2,
        },
        TableRebuildTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_runs: 2,
            expected_version: 2,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate(store, &sqlbuild_schema(&[], &RELEASED_COMPONENTS))
                .await
                .expect("create the store");
            execute(store, BASELINE_ROWS).await;
            let mut before = table_rows(store, &POPULATED_TABLES).await;
            before.pop();
            let shape_before: Vec<String> = schema_shape(store, test_case.dialect)
                .await
                .into_iter()
                .filter(|item| !item.contains("'cancelled'"))
                .collect();
            let migration = Migration {
                name: "widen_run_status",
                sqlite: rebuilt_runs_table(store).await,
                postgres: WIDEN_RUN_STATUS_POSTGRES,
                step: None,
                rebuilds_views: false,
            };

            migrate(store, &sqlbuild_schema(&[migration], &RELEASED_COMPONENTS))
                .await
                .expect("rebuild sqb_runs");
            execute(store, SKIPPED_RUN).await;

            let shape_after: Vec<String> = schema_shape(store, test_case.dialect)
                .await
                .into_iter()
                .filter(|item| !item.contains("'cancelled'"))
                .collect();
            let mut rows = table_rows(store, &POPULATED_TABLES).await;
            let runs = rows.pop().expect("sqb_runs rows");
            assert_eq!(
                (rows, runs.len(), shape_after, recorded_version(store).await),
                (
                    before,
                    test_case.expected_runs,
                    shape_before,
                    Some(test_case.expected_version)
                ),
                "{}: rows, other schema objects and version after the rebuild",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_store_this_build_cannot_upgrade_when_migrating_then_it_is_refused_unchanged() {
    let test_cases = [
        MigrationRefusalTestCase {
            description: "SQLite store from a newer build",
            dialect: &SQLITE_STORE,
            tamper: "UPDATE sqb_schema_version SET version = 99",
            expected_fragments: vec!["schema is version 99, newer than this build's version"],
        },
        MigrationRefusalTestCase {
            description: "SQLite store older than the baseline",
            dialect: &SQLITE_STORE,
            tamper: "UPDATE sqb_schema_version SET checksum = 'unknown', version = NULL",
            expected_fragments: vec!["older than version 1", SQLITE_STORE.recreate_command],
        },
        MigrationRefusalTestCase {
            description: "SQLite store whose schema changed without a migration",
            dialect: &SQLITE_STORE,
            tamper: "UPDATE sqb_schema_version SET checksum = 'unknown'",
            expected_fragments: vec![
                "doesn't match this build's, although both are version",
                SQLITE_STORE.recreate_command,
            ],
        },
        MigrationRefusalTestCase {
            description: "PostgreSQL store from a newer build",
            dialect: &POSTGRES_STORE,
            tamper: "UPDATE sqb_schema_version SET version = 99",
            expected_fragments: vec!["schema is version 99, newer than this build's version"],
        },
        MigrationRefusalTestCase {
            description: "PostgreSQL store older than the baseline",
            dialect: &POSTGRES_STORE,
            tamper: "UPDATE sqb_schema_version SET checksum = 'unknown', version = NULL",
            expected_fragments: vec!["older than version 1", POSTGRES_STORE.recreate_command],
        },
        MigrationRefusalTestCase {
            description: "PostgreSQL store whose schema changed without a migration",
            dialect: &POSTGRES_STORE,
            tamper: "UPDATE sqb_schema_version SET checksum = 'unknown'",
            expected_fragments: vec![
                "doesn't match this build's, although both are version",
                POSTGRES_STORE.recreate_command,
            ],
        },
        MigrationRefusalTestCase {
            description: "SQLite store whose sqlbuild component is from a newer build",
            dialect: &SQLITE_STORE,
            tamper: "UPDATE sqb_schema_components SET version = 99 WHERE component = 'sqlbuild'",
            expected_fragments: vec![
                "sqlbuild schema is version 99, newer than this build's version",
            ],
        },
        MigrationRefusalTestCase {
            description: "SQLite store whose core component changed without a migration",
            dialect: &SQLITE_STORE,
            tamper: "UPDATE sqb_schema_components SET checksum = 'unknown' WHERE component = 'core'",
            expected_fragments: vec![
                "core schema doesn't match this build's, although both are version",
                SQLITE_STORE.recreate_command,
            ],
        },
        MigrationRefusalTestCase {
            description: "PostgreSQL store whose sqlbuild component is from a newer build",
            dialect: &POSTGRES_STORE,
            tamper: "UPDATE sqb_schema_components SET version = 99 WHERE component = 'sqlbuild'",
            expected_fragments: vec![
                "sqlbuild schema is version 99, newer than this build's version",
            ],
        },
        MigrationRefusalTestCase {
            description: "PostgreSQL store whose core component changed without a migration",
            dialect: &POSTGRES_STORE,
            tamper: "UPDATE sqb_schema_components SET checksum = 'unknown' WHERE component = 'core'",
            expected_fragments: vec![
                "core schema doesn't match this build's, although both are version",
                POSTGRES_STORE.recreate_command,
            ],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("create the store");
            execute(store, test_case.tamper).await;
            let version_before = recorded_version(store).await;
            let components_before = component_rows(store).await;

            let error = migrate_store(store)
                .await
                .expect_err("refuse the store")
                .to_string();

            let found: Vec<&str> = test_case
                .expected_fragments
                .iter()
                .copied()
                .filter(|fragment| error.contains(fragment))
                .collect();
            assert_eq!(
                (
                    found,
                    recorded_version(store).await,
                    component_rows(store).await,
                ),
                (
                    test_case.expected_fragments.clone(),
                    version_before,
                    components_before,
                ),
                "{}: {error}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_store_when_planning_its_migration_then_the_plan_is_reported_without_changing_it() {
    let current = current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS));
    let schema = sqlbuild_schema(MIGRATIONS, &COMPONENTS);
    let each = |plan: fn(i64, i64, Vec<String>) -> MigrationPlan| {
        COMPONENTS
            .iter()
            .map(|component| {
                let version = component_version(&schema, component);
                let names = component
                    .migrations
                    .iter()
                    .zip(current + 1..)
                    .map(|(migration, number)| format!("{number:04}_{}", migration.name))
                    .collect();
                (component.name, plan(current, version, names))
            })
            .collect::<Vec<_>>()
    };
    let expected_plans = || {
        (
            StorePlan {
                history: MigrationPlan::Create { version: current },
                components: each(|_, version, _| MigrationPlan::Create { version }),
            },
            StorePlan {
                history: MigrationPlan::Upgrade {
                    from: 1,
                    to: current,
                    names: migration_names(MIGRATIONS, 1),
                },
                components: each(|from, to, names| MigrationPlan::Upgrade { from, to, names }),
            },
            None,
        )
    };
    let expected_after = || {
        (
            StorePlan {
                history: MigrationPlan::Current { version: current },
                components: each(|_, version, _| MigrationPlan::Current { version }),
            },
            MigrationPlan::Upgrade {
                from: current,
                to: current + 1,
                names: vec![format!("{:04}_widen_run_status", current + 1)],
            },
        )
    };
    let test_cases = [
        StoreMigrationPlanTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_plans: expected_plans(),
            expected_after: expected_after(),
        },
        StoreMigrationPlanTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_plans: expected_plans(),
            expected_after: expected_after(),
        },
    ];
    for test_case in test_cases {
        run(async {
            let (Some(empty), Some(baseline)) = (
                open_test_store(test_case.dialect.backend).await,
                open_test_store(test_case.dialect.backend).await,
            ) else {
                return;
            };
            create_unversioned_baseline(
                &baseline.store,
                test_case.dialect,
                test_case.dialect.baseline_checksum,
            )
            .await;

            let plans = (
                plan_store_migration(&empty.store)
                    .await
                    .expect("plan an empty store"),
                plan_store_migration(&baseline.store)
                    .await
                    .expect("plan the baseline store"),
                recorded_version(&baseline.store).await,
            );
            migrate_store(&baseline.store)
                .await
                .expect("upgrade the baseline store");
            let mut with_pending: Vec<Migration> = MIGRATIONS.to_vec();
            with_pending.push(Migration {
                name: "widen_run_status",
                sqlite: "",
                postgres: "",
                step: None,
                rebuilds_views: false,
            });
            let after = (
                plan_store_migration(&baseline.store)
                    .await
                    .expect("plan the upgraded store"),
                migration_plan(
                    &baseline.store,
                    Some((HISTORY_COMPLETE, Some(current))),
                    &sqlbuild_schema(&with_pending, &COMPONENTS),
                )
                .expect("plan a pending migration"),
            );

            assert_eq!(
                (plans, after),
                (test_case.expected_plans, test_case.expected_after),
                "{}",
                test_case.description
            );
            close_test_store(empty).await;
            close_test_store(baseline).await;
        });
    }
}

#[test]
fn given_this_builds_schema_when_checksummed_then_it_matches_the_checksum_pinned_for_its_version() {
    let test_cases = [
        PinnedChecksumTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            line_ending: "\n",
            expected_checksums: SQLITE_CHECKSUMS,
        },
        PinnedChecksumTestCase {
            description: "SQLite store built from a CRLF checkout",
            dialect: &SQLITE_STORE,
            line_ending: "\r\n",
            expected_checksums: SQLITE_CHECKSUMS,
        },
        PinnedChecksumTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            line_ending: "\n",
            expected_checksums: POSTGRES_CHECKSUMS,
        },
        PinnedChecksumTestCase {
            description: "PostgreSQL store built from a CRLF checkout",
            dialect: &POSTGRES_STORE,
            line_ending: "\r\n",
            expected_checksums: POSTGRES_CHECKSUMS,
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let schema = sqlbuild_schema(MIGRATIONS, &COMPONENTS);
            let checked_out = |sql: &str| {
                sql.replace("\r\n", "\n")
                    .replace('\n', test_case.line_ending)
            };
            let postgres = matches!(fixture.store, ControlStore::Postgres(_));
            let current = |name: &str, version: i64| {
                COMPONENTS.iter().any(|component| {
                    component.name == name && component_version(&schema, component) == version
                })
            };
            let actual: Vec<(&str, i64, String)> = COMPONENTS
                .iter()
                .map(|component| {
                    let (text, indexes) = (
                        checked_out(component.schema),
                        checked_out(component.indexes),
                    );
                    let checked = Component {
                        schema: &text,
                        indexes: &indexes,
                        ..*component
                    };
                    (
                        component.name,
                        component_version(&schema, component),
                        component_digest(&checked, postgres),
                    )
                })
                .collect();

            assert_eq!(
                actual,
                test_case
                    .expected_checksums
                    .iter()
                    .filter(|(name, version, _)| current(name, *version))
                    .map(|(name, version, pinned)| (*name, *version, (*pinned).to_owned()))
                    .collect::<Vec<(&str, i64, String)>>(),
                "{}: a component's SQL or the Recall tables changed without a numbered \
                 migration; add one and pin the new version's checksum, never edit a pinned one",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_migration_that_breaks_a_reference_when_migrating_then_it_is_refused_unchanged() {
    let test_cases = [
        BrokenMigrationTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_fragment: "foreign key references; the store is unchanged",
            expected_version: Some(1),
        },
        BrokenMigrationTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_fragment: "violates foreign key constraint",
            expected_version: Some(1),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate(store, &sqlbuild_schema(&[], &RELEASED_COMPONENTS))
                .await
                .expect("create the store");
            let migration = Migration {
                name: "dangling_run_node",
                sqlite: DANGLING_RUN_NODE,
                postgres: DANGLING_RUN_NODE,
                step: None,
                rebuilds_views: false,
            };

            let error = migrate(store, &sqlbuild_schema(&[migration], &RELEASED_COMPONENTS))
                .await
                .expect_err("refuse the migration")
                .to_string();

            assert_eq!(
                (
                    error.contains(test_case.expected_fragment),
                    recorded_version(store).await,
                    table_rows(store, &["sqb_run_nodes"]).await,
                ),
                (true, test_case.expected_version, vec![Vec::new()]),
                "{}: {error}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_a_baseline_run_that_rewrites_history_when_migrating_then_its_request_records_it() {
    let test_cases = [
        RewriteHistoryUpgradeTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_request: json!({"selection": ["model.orders"], "rewrite_history": true}),
        },
        RewriteHistoryUpgradeTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_request: json!({"selection": ["model.orders"], "rewrite_history": true}),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            create_unversioned_baseline(
                store,
                test_case.dialect,
                test_case.dialect.baseline_checksum,
            )
            .await;
            execute(
                store,
                "UPDATE sqb_runs SET rewrite_history = TRUE, \
                 request_json = '{\"selection\": [\"model.orders\"]}'",
            )
            .await;

            migrate_store(store)
                .await
                .expect("upgrade the baseline store");
            let stored = rows(
                store,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1",
                vec![Parameter::Id(
                    uuid::Uuid::parse_str("018f0000-0000-7000-8000-000000000007").expect("run ID"),
                )],
            )
            .await;

            assert_eq!(
                json_column(&stored[0]["request_json"]),
                test_case.expected_request,
                "{}",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_the_shipped_migration_files_when_listed_then_each_number_names_the_one_migration_at_that_version()
 {
    let test_cases = [ShippedMigrationFilesTestCase {
        description: "every migration number has exactly the SQLite and PostgreSQL files of the migration at that version",
        directory: "src/store_migrations/sql",
        expected_mismatches: &[],
    }];
    for test_case in test_cases {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(test_case.directory);
        let shipped: Vec<Migration> = MIGRATIONS
            .iter()
            .chain(SQLBUILD_MIGRATIONS)
            .copied()
            .collect();
        assert_eq!(
            migration_file_mismatches(&directory, BASELINE_VERSION, &shipped),
            test_case.expected_mismatches,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_migration_files_that_clash_or_are_missing_when_listed_then_each_wrong_number_is_reported()
{
    let test_cases = [
        MigrationFilesTestCase {
            description: "two branches that each added migration 0002",
            files: &[
                "0002_large_project_server.sqlite.sql",
                "0002_large_project_server.postgres.sql",
                "0002_plan_polls.sqlite.sql",
                "0002_plan_polls.postgres.sql",
            ],
            migrations: 1,
            expected_mismatches: &[
                "0002: large_project_server.postgres.sql large_project_server.sqlite.sql plan_polls.postgres.sql plan_polls.sqlite.sql / large_project_server",
            ],
        },
        MigrationFilesTestCase {
            description: "a migration listed without its files",
            files: &[
                "0002_large_project_server.sqlite.sql",
                "0002_large_project_server.postgres.sql",
            ],
            migrations: 2,
            expected_mismatches: &["0003:  / attention_acknowledgement_index"],
        },
    ];
    for test_case in test_cases {
        let written = tempfile::tempdir().expect("migration directory");
        for file in test_case.files {
            std::fs::write(written.path().join(file), "SELECT 1").expect("migration file");
        }
        assert_eq!(
            migration_file_mismatches(
                written.path(),
                BASELINE_VERSION,
                &MIGRATIONS[..test_case.migrations]
            ),
            test_case.expected_mismatches,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_the_delivered_decisions_index_when_its_sql_is_read_then_it_lists_the_decision_types_the_listing_reads_in_order()
 {
    let test_cases = [DeliveredDecisionsIndexTestCase {
        description: "the concurrent indexes every open builds",
        sql: SQLBUILD_CONCURRENT_INDEXES,
        expected_matches_listing: true,
    }];
    let predicate = format!("WHERE event_type IN ({});", delivered_scheduler_events());
    for test_case in test_cases {
        assert_eq!(
            test_case.sql.lines().any(|line| {
                line.contains("recall_events_delivered_decisions") && line.ends_with(&predicate)
            }),
            test_case.expected_matches_listing,
            "{}: SQLite uses a partial index only when the query's IN list matches it exactly, so the index names the listing's decision types in the same order",
            test_case.description
        );
    }
}
