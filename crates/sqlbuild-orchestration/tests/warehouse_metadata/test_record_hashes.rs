//! A location and the server hash every history record the same way, so a reconcile uploads only records the server lacks and removes only records the warehouse dropped.

use serde_json::{Value, json};

use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;
use crate::warehouse_metadata::main::reconcile::record_hash::page_record_hash;
use crate::warehouse_metadata::models::{
    WarehouseAuditRecord, WarehouseColumnMigrationRecord, WarehouseConsumptionRecord,
    WarehouseFingerprintRecord, WarehouseFreshnessRecord, WarehouseJanitorRecord,
    WarehouseMicrobatchRecord, WarehouseMigrationRecord, WarehouseNodeResultRecord,
    WarehouseObservationRecord, WarehouseOldNameRecord, WarehouseResourceCostRecord,
};
use crate::warehouse_metadata::tests::helpers::{
    held_hashes, history_record, janitor_event, reconciled_janitor_events, typed_hash,
};
use crate::warehouse_metadata::tests::test_types::{
    ReconcileOutcome, ReconcileTestCase, RecordHashTestCase,
};

/// A source freshness observation as its location reads it.
fn freshness_record() -> Value {
    json!({
        "event_id": "warehouse-observation-1",
        "state_database": null, "state_schema": "main", "source_name": "raw_orders",
        "target_database": null, "target_schema": "main", "target_name": "orders",
        "run_id": "external-command-1", "strategy": "max_column", "value_kind": "integer",
        "data_version": "18446744073709551617", "data_version_hash": "same-data-version",
        "observed_at": "2026-01-01T10:00:00Z",
    })
}

/// A record of each history kind on `backend`, and the hash its location gives that record.
fn test_cases(backend: Backend) -> [RecordHashTestCase; 12] {
    [
        RecordHashTestCase {
            description: "fingerprints",
            backend,
            kind: "fingerprints",
            record: || history_record("fingerprint_lookup.json"),
            typed_hash: typed_hash::<WarehouseFingerprintRecord>,
        },
        RecordHashTestCase {
            description: "source_freshness",
            backend,
            kind: "source_freshness",
            record: freshness_record,
            typed_hash: typed_hash::<WarehouseFreshnessRecord>,
        },
        RecordHashTestCase {
            description: "audit_results",
            backend,
            kind: "audit_results",
            record: || history_record("audit_result_history.json"),
            typed_hash: typed_hash::<WarehouseAuditRecord>,
        },
        RecordHashTestCase {
            description: "janitor_events",
            backend,
            kind: "janitor_events",
            record: || history_record("janitor_event_history.json"),
            typed_hash: typed_hash::<WarehouseJanitorRecord>,
        },
        RecordHashTestCase {
            description: "migrations",
            backend,
            kind: "migrations",
            record: || history_record("migration_history.json"),
            typed_hash: typed_hash::<WarehouseMigrationRecord>,
        },
        RecordHashTestCase {
            description: "old_name_views",
            backend,
            kind: "old_name_views",
            record: || history_record("old_name_history.json"),
            typed_hash: typed_hash::<WarehouseOldNameRecord>,
        },
        RecordHashTestCase {
            description: "microbatches",
            backend,
            kind: "microbatches",
            record: || history_record("microbatch_history.json"),
            typed_hash: typed_hash::<WarehouseMicrobatchRecord>,
        },
        RecordHashTestCase {
            description: "column_migrations",
            backend,
            kind: "column_migrations",
            record: || history_record("column_migration_history.json"),
            typed_hash: typed_hash::<WarehouseColumnMigrationRecord>,
        },
        RecordHashTestCase {
            description: "node_results",
            backend,
            kind: "node_results",
            record: || history_record("node_result_history.json"),
            typed_hash: typed_hash::<WarehouseNodeResultRecord>,
        },
        RecordHashTestCase {
            description: "consumption",
            backend,
            kind: "consumption",
            record: || history_record("consumption_history.json"),
            typed_hash: typed_hash::<WarehouseConsumptionRecord>,
        },
        RecordHashTestCase {
            description: "observations",
            backend,
            kind: "observations",
            record: || history_record("observation_history.json"),
            typed_hash: typed_hash::<WarehouseObservationRecord>,
        },
        RecordHashTestCase {
            description: "resource_costs",
            backend,
            kind: "resource_costs",
            record: || history_record("resource_cost_history.json"),
            typed_hash: typed_hash::<WarehouseResourceCostRecord>,
        },
    ]
}

#[test]
fn given_a_delivered_record_of_each_history_kind_when_its_hashes_are_read_then_the_server_holds_the_hash_its_location_computes()
 {
    let test_cases = [Backend::Sqlite, Backend::Postgres].map(test_cases);
    for test_case in test_cases.into_iter().flatten() {
        let record = (test_case.record)();
        let typed = (test_case.typed_hash)(&record);
        let location = page_record_hash(
            serde_json::from_value(json!(test_case.kind)).expect("kind"),
            &record,
        )
        .expect("location hash");
        let Some(held) = run(held_hashes(
            test_case.backend,
            (test_case.kind, record.clone()),
        )) else {
            continue;
        };
        assert_eq!(
            (held, location),
            (vec![typed.clone()], typed),
            "{:?} {}",
            test_case.backend,
            test_case.description
        );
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
