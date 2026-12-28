//! Per-component schema rows recorded when stores from every shipped version hand their single version over to components.

use crate::control_store::tests::schema::helpers::{
    POSTGRES_STORE, SQLITE_STORE, component_rows, create_unversioned_baseline, execute,
    older_release, recorded_version,
};
use crate::control_store::tests::schema::test_types::{
    ComponentMigrationTestCase, SchemaComponentsTestCase,
};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store_migrations::_helpers::migration::COMPONENTS;
use crate::store_migrations::_helpers::migration::MIGRATIONS;
use crate::store_migrations::_helpers::migration::SQLBUILD_MIGRATIONS;
use crate::store_migrations::_helpers::migration::sqlbuild_schema;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::migrations::main::migrate::migrate;
use dagnet_store::migrations::models::{Component, Migration};
use dagnet_store::migrations::testing::component_digest;
use dagnet_store::migrations::testing::current_version;
use dagnet_store::store::models::ControlStore;

#[test]
fn given_a_store_from_every_version_when_opened_twice_then_each_component_records_its_own_checksum()
{
    let test_cases = [
        SchemaComponentsTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_components: ["core", "publications", "sqlbuild"],
            expected_versions_past_history: [5, 2, 2],
        },
        SchemaComponentsTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_components: ["core", "publications", "sqlbuild"],
            expected_versions_past_history: [5, 2, 2],
        },
    ];
    for test_case in test_cases {
        for applied in 0..MIGRATIONS.len() {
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

                let postgres = matches!(store, ControlStore::Postgres(_));
                let history = current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS));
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
                            .zip(&COMPONENTS)
                            .zip(test_case.expected_versions_past_history)
                            .map(|((name, component), past)| format!(
                                "{name} {} {}",
                                history + past,
                                component_digest(component, postgres)
                            ))
                            .collect(),
                        first.clone(),
                        Some(history),
                    ),
                    "{} at version {}: each component records its own version and checksum, and reopening changes nothing",
                    test_case.description,
                    applied + 1
                );
                close_test_store(fixture).await;
            });
        }
    }
}

#[test]
fn given_a_component_migration_when_a_store_opens_then_only_that_component_moves_to_its_new_version()
 {
    const WIDGETS: &[Migration] = &[Migration {
        name: "widgets",
        sqlite: "CREATE TABLE {prefix}widgets (widget_id BIGINT PRIMARY KEY)",
        postgres: "CREATE TABLE {prefix}widgets (widget_id BIGINT PRIMARY KEY)",
        step: None,
        rebuilds_views: false,
    }];
    let test_cases = [
        ComponentMigrationTestCase {
            description: "SQLite store",
            dialect: &SQLITE_STORE,
            expected_versions_past_history: [5, 2, 3],
        },
        ComponentMigrationTestCase {
            description: "PostgreSQL store",
            dialect: &POSTGRES_STORE,
            expected_versions_past_history: [5, 2, 3],
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(test_case.dialect.backend).await else {
                return;
            };
            let store = &fixture.store;
            migrate_store(store).await.expect("create the store");
            let history = current_version(&sqlbuild_schema(MIGRATIONS, &COMPONENTS));
            let migrations: Vec<Migration> =
                SQLBUILD_MIGRATIONS.iter().chain(WIDGETS).copied().collect();
            let components = [
                COMPONENTS[0],
                COMPONENTS[1],
                Component {
                    migrations: &migrations,
                    ..COMPONENTS[2]
                },
            ];
            let postgres = matches!(store, ControlStore::Postgres(_));

            migrate(store, &sqlbuild_schema(MIGRATIONS, &components))
                .await
                .expect("apply the sqlbuild component's migration");
            execute(store, "INSERT INTO sqb_widgets (widget_id) VALUES (1)").await;

            assert_eq!(
                (
                    component_rows(store)
                        .await
                        .into_iter()
                        .map(|(row, _)| row)
                        .collect::<Vec<String>>(),
                    recorded_version(store).await,
                ),
                (
                    components
                        .iter()
                        .zip(test_case.expected_versions_past_history)
                        .map(|(component, past)| {
                            format!(
                                "{} {} {}",
                                component.name,
                                history + past,
                                component_digest(component, postgres)
                            )
                        })
                        .collect::<Vec<String>>(),
                    Some(history),
                ),
                "{}: the sqlbuild component moves to its next version with its new checksum; core and the history stay where this build puts them",
                test_case.description
            );
            close_test_store(fixture).await;
        });
    }
}
