//! A location and the server hash every history record the same way, so a reconcile uploads only records the server lacks and removes only records the warehouse dropped.

use serde_json::json;

use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::warehouse_metadata::main::ingest::ingest_audit_results::ingest_audit_results;
use crate::warehouse_metadata::main::ingest::ingest_column_migrations::ingest_column_migrations;
use crate::warehouse_metadata::main::ingest::ingest_consumption::ingest_consumption;
use crate::warehouse_metadata::main::ingest::ingest_fingerprints::ingest_fingerprints;
use crate::warehouse_metadata::main::ingest::ingest_janitor_events::ingest_janitor_events;
use crate::warehouse_metadata::main::ingest::ingest_microbatches::ingest_microbatches;
use crate::warehouse_metadata::main::ingest::ingest_migrations::ingest_migrations;
use crate::warehouse_metadata::main::ingest::ingest_node_results::ingest_node_results;
use crate::warehouse_metadata::main::ingest::ingest_observations::ingest_observations;
use crate::warehouse_metadata::main::ingest::ingest_old_name_views::ingest_old_name_views;
use crate::warehouse_metadata::main::ingest::ingest_resource_costs::ingest_resource_costs;
use crate::warehouse_metadata::main::ingest::ingest_source_freshness::ingest_source_freshness;
use crate::warehouse_metadata::main::reconcile::record_hash::page_record_hash;
use crate::warehouse_metadata::models::{
    WarehouseAuditRecord, WarehouseColumnMigrationRecord, WarehouseConsumptionRecord,
    WarehouseFingerprintRecord, WarehouseFreshnessRecord, WarehouseJanitorRecord,
    WarehouseMicrobatchRecord, WarehouseMigrationRecord, WarehouseNodeResultRecord,
    WarehouseObservationRecord, WarehouseOldNameRecord, WarehouseResourceCostRecord,
};
use crate::warehouse_metadata::tests::helpers::{
    freshness_record, held_hashes, history_record, janitor_event, reconciled_janitor_events,
    skewed_janitor_events, typed_hash,
};
use crate::warehouse_metadata::tests::test_types::{
    ReconcileOutcome, ReconcileTestCase, RecordHashTestCase, SkewedHashTestCase,
};

#[test]
fn given_a_delivered_record_of_each_history_kind_when_its_hashes_are_read_then_the_server_holds_the_hash_its_location_computes()
 {
    let test_cases = [
        RecordHashTestCase {
            description: "fingerprints",
            kind: "fingerprints",
            record: || history_record("fingerprint_lookup.json"),
            ingest: |store, scope, page| Box::pin(ingest_fingerprints(store, scope, page)),
            expected_hash: typed_hash::<WarehouseFingerprintRecord>,
        },
        RecordHashTestCase {
            description: "source_freshness",
            kind: "source_freshness",
            record: freshness_record,
            ingest: |store, scope, page| Box::pin(ingest_source_freshness(store, scope, page)),
            expected_hash: typed_hash::<WarehouseFreshnessRecord>,
        },
        RecordHashTestCase {
            description: "audit_results",
            kind: "audit_results",
            record: || history_record("audit_result_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_audit_results(store, scope, page)),
            expected_hash: typed_hash::<WarehouseAuditRecord>,
        },
        RecordHashTestCase {
            description: "janitor_events",
            kind: "janitor_events",
            record: || history_record("janitor_event_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_janitor_events(store, scope, page)),
            expected_hash: typed_hash::<WarehouseJanitorRecord>,
        },
        RecordHashTestCase {
            description: "migrations",
            kind: "migrations",
            record: || history_record("migration_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_migrations(store, scope, page)),
            expected_hash: typed_hash::<WarehouseMigrationRecord>,
        },
        RecordHashTestCase {
            description: "old_name_views",
            kind: "old_name_views",
            record: || history_record("old_name_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_old_name_views(store, scope, page)),
            expected_hash: typed_hash::<WarehouseOldNameRecord>,
        },
        RecordHashTestCase {
            description: "microbatches",
            kind: "microbatches",
            record: || history_record("microbatch_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_microbatches(store, scope, page)),
            expected_hash: typed_hash::<WarehouseMicrobatchRecord>,
        },
        RecordHashTestCase {
            description: "column_migrations",
            kind: "column_migrations",
            record: || history_record("column_migration_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_column_migrations(store, scope, page)),
            expected_hash: typed_hash::<WarehouseColumnMigrationRecord>,
        },
        RecordHashTestCase {
            description: "node_results",
            kind: "node_results",
            record: || history_record("node_result_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_node_results(store, scope, page)),
            expected_hash: typed_hash::<WarehouseNodeResultRecord>,
        },
        RecordHashTestCase {
            description: "consumption",
            kind: "consumption",
            record: || history_record("consumption_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_consumption(store, scope, page)),
            expected_hash: typed_hash::<WarehouseConsumptionRecord>,
        },
        RecordHashTestCase {
            description: "observations",
            kind: "observations",
            record: || history_record("observation_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_observations(store, scope, page)),
            expected_hash: typed_hash::<WarehouseObservationRecord>,
        },
        RecordHashTestCase {
            description: "resource_costs",
            kind: "resource_costs",
            record: || history_record("resource_cost_history.json"),
            ingest: |store, scope, page| Box::pin(ingest_resource_costs(store, scope, page)),
            expected_hash: typed_hash::<WarehouseResourceCostRecord>,
        },
    ];
    for test_case in test_cases {
        let record = (test_case.record)();
        let location = page_record_hash(
            serde_json::from_value(json!(test_case.kind)).expect("kind"),
            &record,
        )
        .expect("location hash");
        for backend in [Backend::Sqlite, Backend::Postgres] {
            let Some(held) = run(held_hashes(
                backend,
                (test_case.kind, record.clone(), test_case.ingest),
            )) else {
                continue;
            };
            assert_eq!(
                (held, location.clone()),
                (
                    vec![(test_case.expected_hash)(&record)],
                    (test_case.expected_hash)(&record)
                ),
                "{backend:?} {}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_mirrored_rows_with_and_without_hashes_when_a_location_reconciles_then_only_missing_hashes_fill_and_dropped_rows_go()
 {
    fn sorted(hashes: &[&String]) -> Vec<String> {
        let mut hashes: Vec<String> = hashes.iter().map(|hash| (*hash).clone()).collect();
        hashes.sort();
        hashes
    }
    let expected_outcome: fn(&[String; 3]) -> ReconcileOutcome = |[a, b, c]| {
        (
            sorted(&[a, c]),
            false,
            sorted(&[a, b, c]),
            sorted(&[a, b, c])[1..].to_vec(),
            true,
            sorted(&[a, b]),
            2,
        )
    };
    let test_cases = [
        ReconcileTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_outcome,
        },
        ReconcileTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_outcome,
        },
    ];
    let delivered =
        ["a", "b", "c"].map(|name| typed_hash::<WarehouseJanitorRecord>(&janitor_event(name)));
    for test_case in test_cases {
        let Some(outcome) = run(reconciled_janitor_events(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            outcome,
            (test_case.expected_outcome)(&delivered),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_row_hashed_by_another_release_when_a_reconcile_resends_it_and_names_its_stored_hash_then_the_row_stays_with_the_locations_hash()
 {
    let expected_outcome: fn(&[String; 2]) -> (Vec<String>, u64) = |[a, b]| {
        let mut held = vec![a.clone(), b.clone()];
        held.sort();
        (held, 2)
    };
    let test_cases = [
        SkewedHashTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_outcome,
        },
        SkewedHashTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_outcome,
        },
    ];
    let delivered =
        ["a", "b"].map(|name| typed_hash::<WarehouseJanitorRecord>(&janitor_event(name)));
    for test_case in test_cases {
        let Some(outcome) = run(skewed_janitor_events(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            outcome,
            (test_case.expected_outcome)(&delivered),
            "{}",
            test_case.description
        );
    }
}
