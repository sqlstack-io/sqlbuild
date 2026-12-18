//! Per-component schema rows seeded from `sqb_schema_version` on stores from every shipped version.

use crate::control_store::tests::schema::helpers::{
    POSTGRES_STORE, SQLITE_STORE, component_rows, create_unversioned_baseline, older_release,
    recorded_version,
};
use crate::control_store::tests::schema::test_types::SchemaComponentsTestCase;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store_migrations::_helpers::migration::MIGRATIONS;
use crate::store_migrations::_helpers::migration::sqlbuild_schema;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::migrations::testing::current_version;
use dagnet_store::migrations::testing::schema_digest;
use dagnet_store::store::models::ControlStore;

#[test]
fn given_a_store_from_every_version_when_opened_twice_then_components_follow_its_schema_version() {
    let test_cases = [
        SchemaComponentsTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_components: ["core", "sqlbuild"],
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS)),
        },
        SchemaComponentsTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_components: ["core", "sqlbuild"],
            expected_version: current_version(&sqlbuild_schema(MIGRATIONS)),
        },
    ];
    for test_case in test_cases {
        for applied in 0..=MIGRATIONS.len() {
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
                older_release(store, applied).await;

                migrate_store(store).await.expect("first open");
                let first = component_rows(store).await;
                migrate_store(store).await.expect("second open");
                let second = component_rows(store).await;

                let digest = schema_digest(
                    &sqlbuild_schema(MIGRATIONS),
                    matches!(store, ControlStore::Postgres(_)),
                );
                assert_eq!(
                    (
                        first
                            .iter()
                            .map(|(seed, _)| seed.clone())
                            .collect::<Vec<String>>(),
                        second,
                        recorded_version(store).await,
                    ),
                    (
                        test_case
                            .expected_components
                            .iter()
                            .map(|component| format!(
                                "{component} {} {digest}",
                                test_case.expected_version
                            ))
                            .collect(),
                        first.clone(),
                        Some(test_case.expected_version),
                    ),
                    "{} at version {}: both components follow the schema version, and reopening changes nothing",
                    test_case.description,
                    applied + 1
                );
                close_test_store(fixture).await;
            });
        }
    }
}
