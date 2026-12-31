//! Real control-store integration coverage; both engines exercise the same public contract.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use dagnet_core::digest::main::sha256_hex::sha256_hex;

use crate::control_store::main::open_store::open_store;
use crate::snapshots::_helpers::preparation::prepare_snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use dagnet_store::store::testing::{HOLD_CPU, LONGEST_HOLD, STATEMENTS, TURNS};
use serde_json::json;
use uuid::Uuid;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::replica_helpers::second_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, costliest_writer_turn, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::snapshots::main::publication::prune_snapshots::prune_snapshots;
use crate::snapshots::models::SnapshotRetention;
use crate::snapshots::tests::test_types::{HoldSample, PublicationTurns, SchemaRejectionCase};
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::Parameter;

pub(super) fn snapshot(location_id: Uuid) -> SnapshotInput {
    SnapshotInput {
        location_id,
        target: "development".into(),
        generation: 1,
        git_revision: None,
        git_dirty: true,
        git_author: None,
        image_id: None,
        environment_hash: "synthetic-environment".into(),
        sqb_version: crate::releases::constants::TEST_RELEASE.into(),
        nodes: BTreeMap::from([
            (
                "customers".into(),
                SnapshotNode {
                    kind: "model".into(),
                    definition: json!({"materialization": "table", "columns": ["customer_id"]}),
                    raw_sql: Some("select 1 as customer_id".into()),
                    compiled_sql: Some("select 1 as customer_id".into()),
                    python_source: None,
                },
            ),
            (
                "orders".into(),
                SnapshotNode {
                    kind: "model".into(),
                    definition: json!({"dependencies": ["customers"], "materialization": "view"}),
                    raw_sql: Some("select customer_id from ref('customers')".into()),
                    compiled_sql: Some("select customer_id from main.customers".into()),
                    python_source: Some("# display only: orders".into()),
                },
            ),
        ]),
        documents: BTreeMap::from([("lineage".into(), json!({"orders": ["customers"]}))]),
    }
}

async fn exercise_snapshot_contract(store: &ControlStore) -> i64 {
    let second = second_store(store).await;
    let (first, second_migration) = tokio::join!(migrate_store(store), migrate_store(&second));
    first.expect("first migration succeeds");
    second_migration.expect("concurrent migration succeeds");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("create test location");
    assert!(
        current_snapshot(store, location, "development")
            .await
            .expect("read empty target")
            .is_none()
    );
    let mut input = snapshot(location);
    let initial = publish_snapshot(store, &input)
        .await
        .expect("publish initial snapshot");
    let loaded = current_snapshot(store, location, "development")
        .await
        .expect("read initial snapshot")
        .expect("initial snapshot exists");
    assert_eq!(loaded.record, initial);
    assert_eq!(loaded.nodes, input.nodes);
    assert_eq!(loaded.documents, input.documents);
    assert_eq!(
        loaded
            .changes
            .iter()
            .map(|change| (change.subject_key.as_str(), change.change_kind.as_str()))
            .collect::<Vec<_>>(),
        [("customers", "added"), ("orders", "added")]
    );

    // Container insertion order and the generation do not affect the content address.
    input.generation = 2;
    input
        .nodes
        .get_mut("orders")
        .expect("orders node exists")
        .definition = json!({"materialization": "view", "dependencies": ["customers"]});
    let unchanged = publish_snapshot(store, &input)
        .await
        .expect("publish reordered definition");
    assert_eq!(unchanged.manifest_digest, initial.manifest_digest);
    assert!(
        current_snapshot(store, location, "development")
            .await
            .expect("read unchanged snapshot")
            .expect("unchanged snapshot exists")
            .changes
            .is_empty()
    );
    assert!(matches!(
        publish_snapshot(store, &input).await,
        Err(ControlError::StaleGeneration)
    ));

    // Column metadata lives outside node identity: new expression ranges alone keep every node
    // hash and record no node change.
    let before = input.clone();
    input.generation = 3;
    input.documents.insert(
        "columns".into(),
        json!({"orders": {"customer_id": {"expression_range": [7, 18]}}}),
    );
    let hashes = |snapshot: &SnapshotInput| {
        prepare_snapshot(snapshot, &snapshot.documents)
            .expect("prepare snapshot")
            .nodes
            .into_iter()
            .map(|(key, node)| (key, node.hash))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(hashes(&input), hashes(&before));
    let ranged = publish_snapshot(store, &input)
        .await
        .expect("publish expression ranges only");
    assert_ne!(ranged.manifest_digest, unchanged.manifest_digest);
    let loaded = current_snapshot(store, location, "development")
        .await
        .expect("read ranged snapshot")
        .expect("ranged snapshot exists");
    assert!(loaded.changes.is_empty());
    assert_eq!(loaded.documents, input.documents);

    input.generation = 4;
    input
        .nodes
        .get_mut("orders")
        .expect("orders node exists")
        .compiled_sql = Some("select customer_id + 5 from main.customers".into());
    let changed = publish_snapshot(store, &input)
        .await
        .expect("publish changed SQL");
    assert_ne!(changed.manifest_digest, ranged.manifest_digest);
    let loaded = current_snapshot(store, location, "development")
        .await
        .expect("read changed snapshot")
        .expect("changed snapshot exists");
    assert_eq!(loaded.nodes, input.nodes);
    assert_eq!(loaded.changes.len(), 1);
    assert_eq!(loaded.changes[0].subject_key, "orders");
    assert_eq!(loaded.changes[0].change_kind, "changed");
    assert_ne!(loaded.changes[0].before_hash, loaded.changes[0].after_hash);

    // One target's generation does not suppress another target's first publication.
    input.target = "testing".into();
    input.generation = 1;
    publish_snapshot(store, &input)
        .await
        .expect("publish another target");
    assert_eq!(
        current_snapshot(store, location, "development")
            .await
            .expect("read development target")
            .expect("development target exists")
            .record
            .generation,
        4
    );
    assert_eq!(
        current_snapshot(store, location, "testing")
            .await
            .expect("read testing target")
            .expect("testing target exists")
            .record
            .generation,
        1
    );

    let mut mixed = input.clone();
    mixed.generation = 2;
    let orders = mixed.nodes.remove("orders").expect("orders node");
    mixed.nodes.insert("Z_orders".into(), orders.clone());
    mixed.nodes.insert("customers".into(), orders);
    publish_snapshot(store, &mixed)
        .await
        .expect("publish mixed changes");
    let changed = current_snapshot(store, location, "testing")
        .await
        .expect("read mixed changes")
        .expect("testing snapshot exists");
    assert_eq!(
        changed
            .changes
            .iter()
            .map(|change| (change.subject_key.as_str(), change.change_kind.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Z_orders", "added"),
            ("customers", "changed"),
            ("orders", "removed")
        ]
    );

    input.target = "development".into();
    input.generation = 5;
    input.nodes.remove("orders");
    publish_snapshot(store, &input)
        .await
        .expect("publish node removal");
    let loaded = current_snapshot(store, location, "development")
        .await
        .expect("read node removal")
        .expect("snapshot exists after removal");
    assert_eq!(loaded.changes.len(), 1);
    assert_eq!(loaded.changes[0].change_kind, "removed");
    assert_eq!(loaded.changes[0].subject_key, "orders");
    assert!(loaded.changes[0].after_hash.is_none());

    // The newer compiler wins regardless of which publisher takes the transaction lock first.
    let mut older = input.clone();
    older.generation = 6;
    input.generation = 7;
    input
        .nodes
        .get_mut("customers")
        .expect("customers node exists")
        .compiled_sql = Some("select 6 as customer_id".into());
    let (old_result, new_result) = tokio::join!(
        publish_snapshot(store, &older),
        publish_snapshot(&second, &input)
    );
    assert!(old_result.is_ok() || matches!(old_result, Err(ControlError::StaleGeneration)));
    new_result.expect("new generation wins");
    let loaded = current_snapshot(store, location, "development")
        .await
        .expect("read winning snapshot")
        .expect("winning snapshot exists");
    assert_eq!(loaded.record.generation, 7);
    assert_eq!(loaded.nodes, input.nodes);
    close_store(second).await;
    loaded.record.generation
}

pub(super) async fn snapshot_contract(backend: Backend) -> Option<i64> {
    let test_store = open_test_store(backend).await?;
    let generation = exercise_snapshot_contract(&test_store.store).await;
    verify_sqlite_deduplication(&test_store.store);
    close_test_store(test_store).await;
    Some(generation)
}

fn verify_sqlite_deduplication(store: &ControlStore) {
    let ControlStore::Sqlite(path) = store else {
        return;
    };
    let connection = rusqlite::Connection::open(path).expect("inspect control store");
    let definitions: i64 = connection
        .query_row("SELECT count(*) FROM sqb_node_definitions", [], |row| {
            row.get(0)
        })
        .expect("count immutable definitions");
    // Two initial nodes, one changed source, and one changed customer; unchanged targets reuse them.
    assert_eq!(definitions, 4);
    let sources: i64 = connection
        .query_row("SELECT count(*) FROM sqb_source_texts", [], |row| {
            row.get(0)
        })
        .expect("count shared sources");
    assert_eq!(sources, 6);
}

pub(super) async fn sqlite_failed_publish_and_schema_floor() -> i64 {
    let directory = tempfile::tempdir().expect("create test directory");
    let path = directory.path().join("control.sqlite3");
    let store = open_store(path.to_str().expect("UTF-8 test path"))
        .await
        .expect("open test store");
    migrate_store(&store).await.expect("migrate test store");
    let location = create_location(&store, "orders", "test-admin")
        .await
        .expect("create test location");
    let mut input = snapshot(location);
    let good = publish_snapshot(&store, &input)
        .await
        .expect("publish good snapshot");
    let connection = rusqlite::Connection::open(&path).expect("open fault injection connection");
    migrate_store(&store)
        .await
        .expect("repeat schema creation without changes");
    assert_eq!(
        current_snapshot(&store, location, "development")
            .await
            .expect("read store after repeated startup")
            .expect("snapshot survives repeated startup")
            .record,
        good
    );
    // Fail after immutable bodies were inserted but before switching the current pointer.
    connection.execute_batch("CREATE TRIGGER fail_snapshot_switch BEFORE UPDATE ON sqb_current_snapshots BEGIN SELECT RAISE(ABORT, 'synthetic publication failure'); END").expect("install publication failure");
    input.generation = 2;
    input
        .nodes
        .get_mut("orders")
        .expect("orders node exists")
        .compiled_sql = Some("select 99".into());
    assert!(publish_snapshot(&store, &input).await.is_err());
    assert_eq!(
        current_snapshot(&store, location, "development")
            .await
            .expect("read preserved snapshot")
            .expect("last good snapshot exists")
            .record,
        good
    );
    let count: i64 = connection
        .query_row("SELECT count(*) FROM sqb_snapshots", [], |row| row.get(0))
        .expect("count committed snapshots");
    assert_eq!(count, 1);
    connection
        .execute_batch("DROP TRIGGER fail_snapshot_switch")
        .expect("remove injected failure");
    let recovered = publish_snapshot(&store, &input)
        .await
        .expect("retry publication");
    for case in [SchemaRejectionCase {
        description: "schema checksum changed",
        update_sql: "UPDATE sqb_schema_version SET checksum='different'",
    }] {
        connection
            .execute_batch(case.update_sql)
            .expect("apply synthetic schema incompatibility");
        let ControlStore::Sqlite(path) = &store else {
            unreachable!("snapshot recovery runs on SQLite")
        };
        let path = path.to_string_lossy();
        assert!(
            matches!(migrate_store(&store).await,
                Err(ControlError::Schema(message))
                    if message.contains(&format!("run: rm -f '{path}' '{path}-wal' '{path}-shm'"))),
            "{}",
            case.description
        );
    }
    recovered.generation
}

/// Retained generations for one location and target, and counts that expose orphaned content.
pub(super) async fn retained_snapshot_state(store: &ControlStore, location_id: Uuid) -> Vec<i64> {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("snapshot state");
    let (transaction, rows) = dagnet_store::store::main::query::query(
        transaction,
        "SELECT generation FROM sqb_snapshots WHERE location_id=$1 ORDER BY generation",
        vec![dagnet_store::store::models::Parameter::Id(location_id)],
    )
    .await
    .expect("generations");
    commit(transaction).await.expect("snapshot state read");
    rows.iter()
        .map(|row| row["generation"].as_i64().expect("generation"))
        .collect()
}

/// Source texts and unreferenced source texts.
pub(super) async fn retention_counts(store: &ControlStore) -> (i64, i64) {
    let transaction = begin(store, TransactionMode::Read)
        .await
        .expect("retention counts");
    let (transaction, rows) = dagnet_store::store::main::query::query(
        transaction,
        "SELECT (SELECT COUNT(*) FROM sqb_source_texts) AS texts, \
         (SELECT COUNT(*) FROM sqb_source_texts t WHERE NOT EXISTS \
            (SELECT 1 FROM sqb_snapshot_sources s WHERE s.text_hash=t.text_hash)) AS orphans",
        vec![],
    )
    .await
    .expect("counts");
    commit(transaction).await.expect("retention counts read");
    let count = |name: &str| rows[0][name].as_i64().expect("count");
    (count("texts"), count("orphans"))
}

/// The two-node test snapshot read by `current_snapshot`, the shared whole-snapshot read twice at once, and a one-node selection; every body must arrive as hexadecimal text.
pub(super) async fn whole_snapshot_reads(
    backend: Backend,
) -> Option<crate::snapshots::tests::test_types::WholeSnapshotReads> {
    use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
    use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;

    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("create test location");
    let published = publish_snapshot(store, &snapshot(location))
        .await
        .expect("publish");
    let current = current_snapshot(store, location, "development")
        .await
        .expect("current snapshot")
        .expect("published snapshot");
    let (first, second) = tokio::join!(
        snapshot_nodes(store, published.snapshot_id),
        snapshot_nodes(store, published.snapshot_id)
    );
    let (first, second) = (first.expect("shared read"), second.expect("shared read"));
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, selected) = read_snapshot_nodes(
        transaction,
        published.snapshot_id,
        &["orders".to_owned()].into(),
    )
    .await
    .expect("selected read");
    commit(transaction).await.expect("close read");
    let reads = crate::snapshots::tests::test_types::WholeSnapshotReads {
        current_nodes: current.nodes.len(),
        current_sources: current
            .nodes
            .values()
            .filter(|node| node.compiled_sql.is_some())
            .count(),
        current_documents: current.documents.len(),
        shared_nodes: first.len(),
        selected_nodes: selected.len(),
        one_shared_copy: std::sync::Arc::ptr_eq(&first, &second),
    };
    close_test_store(test_store).await;
    Some(reads)
}

/// Whether a whole-snapshot read finished within half a second while another holder had the whole memory budget, and the nodes it read once the budget was free.
pub(super) async fn budgeted_read(backend: Backend) -> Option<(bool, usize)> {
    use crate::snapshots::_helpers::whole_snapshot::read_budgeted;
    use crate::snapshots::constants::SNAPSHOT_DECODE_BUDGET_MIB;
    use crate::snapshots::models::SnapshotNodeCache;

    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("create test location");
    let published = publish_snapshot(store, &snapshot(location))
        .await
        .expect("publish");
    let cache = SnapshotNodeCache::new();
    let held = cache
        .budget
        .acquire_many(SNAPSHOT_DECODE_BUDGET_MIB)
        .await
        .expect("hold the budget");
    let finished_while_held = tokio::time::timeout(
        std::time::Duration::from_millis(500),
        read_budgeted(&cache, store, published.snapshot_id),
    )
    .await
    .is_ok();
    drop(held);
    let nodes = read_budgeted(&cache, store, published.snapshot_id)
        .await
        .expect("read once the budget is free")
        .0
        .len();
    close_test_store(test_store).await;
    Some((finished_while_held, nodes))
}

/// Publishes `prod` and `staging` snapshots and a development one, reads the three in turn twice, and returns whether each was still decoded at its second read. With `capacity` the reads use a cache of their own that size, and the result also has the cache's summary up to its held bytes, and whether a second summary found nothing to report; without it they use the server's shared cache.
pub(super) async fn cached_snapshot_reads(
    backend: Backend,
    capacity: Option<u64>,
) -> Option<([bool; 3], Option<(String, bool)>)> {
    use crate::snapshots::_helpers::whole_snapshot::{
        SNAPSHOT_NODES, cache_summary, cached_nodes, slot,
    };
    use crate::snapshots::main::publication::publish_development_snapshot::publish_development_snapshot;
    use crate::snapshots::models::SnapshotNodeCache;

    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("create test location");
    let mut snapshots: Vec<Uuid> = Vec::new();
    for target in ["prod", "staging"] {
        let mut input = snapshot(location);
        input.target = target.into();
        let published = publish_snapshot(store, &input).await.expect("publish");
        snapshots.push(published.snapshot_id);
    }
    let development = publish_development_snapshot(store, &snapshot(location))
        .await
        .expect("publish development");
    snapshots.push(development.snapshot_id);
    let own = SnapshotNodeCache::new();
    own.capacity.store(
        capacity.unwrap_or_default(),
        std::sync::atomic::Ordering::Relaxed,
    );
    let cache: &SnapshotNodeCache = capacity.map_or(&SNAPSHOT_NODES, |_| &own);
    for snapshot_id in &snapshots {
        cached_nodes(cache, store, *snapshot_id)
            .await
            .expect("first read");
    }
    let mut decoded = [false; 3];
    for (index, snapshot_id) in snapshots.iter().enumerate() {
        decoded[index] = slot(cache, *snapshot_id).initialized();
        cached_nodes(cache, store, *snapshot_id)
            .await
            .expect("second read");
    }
    let summary = capacity.map(|_| {
        let line = cache_summary(cache).unwrap_or_default();
        let held = line.find(" held_mib").unwrap_or(line.len());
        (line[..held].to_owned(), cache_summary(cache).is_none())
    });
    close_test_store(test_store).await;
    Some((decoded, summary))
}

/// Whether a publication's snapshot was decoded into the shared cache without any reader decoding it: once the background decode has started, waiting on its cache cell with a decode that always fails returns the background result, and whether `current_snapshot` then finished within half a second while another holder had the whole memory budget.
pub(super) async fn warmed_reads(backend: Backend) -> Option<(bool, bool)> {
    use std::time::Duration;

    use crate::snapshots::_helpers::whole_snapshot::{SNAPSHOT_NODES, slot};
    use crate::snapshots::constants::SNAPSHOT_DECODE_BUDGET_MIB;
    use crate::snapshots::types::SnapshotNodes;

    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("create test location");
    let published = publish_snapshot(store, &snapshot(location))
        .await
        .expect("publish");
    tokio::task::yield_now().await;
    let unread = slot(&SNAPSHOT_NODES, published.snapshot_id)
        .get_or_try_init(|| async { Err::<SnapshotNodes, ()>(()) })
        .await
        .is_err();
    let held = SNAPSHOT_NODES
        .budget
        .acquire_many(SNAPSHOT_DECODE_BUDGET_MIB)
        .await
        .expect("hold the budget");
    let read_while_held = tokio::time::timeout(
        Duration::from_millis(500),
        current_snapshot(store, location, "development"),
    )
    .await
    .is_ok_and(|current| current.is_ok_and(|current| current.is_some()));
    drop(held);
    close_test_store(test_store).await;
    Some((!unread, read_while_held))
}

/// A snapshot whose models call functions directly and through other models, and whose loader and asset read models that call other functions.
fn function_snapshot(location_id: Uuid) -> SnapshotInput {
    let node = |kind: &str, deps: &[&str]| SnapshotNode {
        kind: kind.into(),
        definition: json!({ "deps": deps }),
        raw_sql: None,
        compiled_sql: None,
        python_source: None,
    };
    SnapshotInput {
        nodes: BTreeMap::from([
            (
                "model:orders".into(),
                node("model", &["model:stg_orders", "source:raw_orders"]),
            ),
            (
                "model:stg_orders".into(),
                node("model", &["udf:order_double"]),
            ),
            ("udf:order_double".into(), node("udf", &["udf:order_round"])),
            ("udf:order_round".into(), node("udf", &[])),
            (
                "source:raw_orders".into(),
                node("source", &["loader:orders_loader"]),
            ),
            (
                "loader:orders_loader".into(),
                node("loader", &["model:customers"]),
            ),
            (
                "model:customers".into(),
                node("model", &["table_fn:customer_lookup"]),
            ),
            ("table_fn:customer_lookup".into(), node("table_fn", &[])),
            (
                "asset:export_orders".into(),
                node("asset", &["model:returns"]),
            ),
            ("model:returns".into(), node("model", &["udf:order_bonus"])),
            ("udf:order_bonus".into(), node("udf", &[])),
            (
                "load:raw_exports".into(),
                node("load", &["asset:export_orders"]),
            ),
        ]),
        documents: BTreeMap::new(),
        ..snapshot(location_id)
    }
}

/// `selection` with the functions a build of it plans, on a published `function_snapshot`, gaining only `allowed` functions.
pub(super) async fn needed_functions_on_snapshot(
    backend: Backend,
    (selection, allowed): (&[&str], &[&str]),
) -> Option<Vec<String>> {
    use crate::snapshots::main::write_sets::needed_functions::needed_functions;

    let test_store = open_test_store(backend).await?;
    let store = &test_store.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("create test location");
    let snapshot = function_snapshot(location);
    let published = publish_snapshot(store, &snapshot).await.expect("publish");
    let allowed: BTreeSet<String> = allowed.iter().map(|key| (*key).to_owned()).collect();
    let (transaction, needed) = needed_functions(
        begin(store, TransactionMode::Read).await.expect("read"),
        published.snapshot_id,
        (
            &selection.iter().map(|key| (*key).to_owned()).collect(),
            &allowed,
        ),
    )
    .await
    .expect("needed functions");
    commit(transaction).await.expect("commit");
    close_test_store(test_store).await;
    Some(needed.into_iter().collect())
}

/// Hash text per node, which compresses about as poorly as real documentation: enough over 300 nodes that their definitions take several statements.
const NODE_TEXT_HASHES: usize = 400;

/// `nodes` models with SQL and hash-text descriptions that depend only on their names, so every generation republishes the same content.
pub(super) fn project(location: Uuid, nodes: usize, generation: i64) -> SnapshotInput {
    let mut input = snapshot(location);
    input.generation = generation;
    for index in 0..nodes {
        let name = format!("orders_{index:04}");
        let description: String = (0..NODE_TEXT_HASHES)
            .map(|piece| sha256_hex(format!("{name}/{piece}").as_bytes()))
            .collect();
        let sql = format!("select order_id from main.orders_{index:04}");
        input.nodes.insert(
            format!("model:{name}"),
            SnapshotNode {
                kind: "model".into(),
                definition: json!({"name": name, "description": description}),
                raw_sql: Some(sql.clone()),
                compiled_sql: Some(sql),
                python_source: None,
            },
        );
    }
    input
}

/// The writer turns publishing `input` took.
pub(super) async fn publication_turns(
    store: &ControlStore,
    input: &SnapshotInput,
) -> PublicationTurns {
    let (published, turns) = counted_publication(store, input).await;
    published.expect("publish");
    turns
}

/// Ten thousand nodes of one model first published on a fresh `backend` store, as one sample; `None` without the backend.
pub(super) async fn first_large_publication(backend: Backend) -> Option<HoldSample> {
    let fixture = open_test_store(backend).await?;
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let mut input = crate::runs::tests::helpers::snapshot(location);
    let model = input.nodes["orders"].clone();
    input
        .nodes
        .extend((0..10_000).map(|node| (format!("node_{node:03}"), model.clone())));
    let ((published, turns), held, cpu) = LONGEST_HOLD
        .scope(
            Cell::new(Duration::ZERO),
            HOLD_CPU.scope(Cell::new((None, None)), async {
                let counted = counted_publication(store, &input).await;
                (
                    counted,
                    LONGEST_HOLD.with(Cell::get),
                    HOLD_CPU.with(Cell::get).1,
                )
            }),
        )
        .await;
    let held: Option<Duration> = published
        .map(|_| Some(held))
        .or_else(|error| {
            matches!(error, ControlError::WriterBudgetExceeded(_))
                .then_some(None)
                .ok_or(error)
        })
        .expect("publish");
    close_test_store(fixture).await;
    Some(HoldSample {
        held,
        cpu,
        final_turn_statements: turns.final_turn_statements,
    })
}

/// `rounds` samples of `first_large_publication` on each of `backends`, swapping which publishes first every round so load on the machine falls on both alike; `None` without PostgreSQL.
pub(super) fn alternating_large_publications(
    backends: [Backend; 2],
    rounds: usize,
) -> Option<[Vec<HoldSample>; 2]> {
    let mut samples: [Vec<HoldSample>; 2] = [Vec::new(), Vec::new()];
    for order in [[0, 1], [1, 0]].into_iter().cycle().take(rounds) {
        for index in order {
            samples[index].push(run(first_large_publication(backends[index]))?);
        }
    }
    Some(samples)
}

/// What publishing `input` returned and the writer turns it took.
async fn counted_publication(
    store: &ControlStore,
    input: &SnapshotInput,
) -> (Result<SnapshotRecord, ControlError>, PublicationTurns) {
    let (published, turns) = STATEMENTS
        .scope(
            Cell::new(0),
            TURNS.scope(RefCell::new(Vec::new()), async {
                let published = publish_snapshot(store, input).await;
                (published, TURNS.with(RefCell::take))
            }),
        )
        .await;
    let staging: Vec<usize> = turns
        .iter()
        .filter(|(mode, _)| *mode == TransactionMode::Write)
        .map(|(_, statements)| *statements)
        .collect();
    let counted = PublicationTurns {
        staging_turns: staging.len(),
        largest_staging_turn: staging.into_iter().max().unwrap_or_default(),
        final_turn_statements: turns
            .iter()
            .filter(|(mode, _)| *mode == TransactionMode::Publish)
            .map(|(_, statements)| *statements)
            .sum(),
    };
    (published, counted)
}

/// On a fresh SQLite store, `snapshots` generations of one target that nothing references, stored as bare snapshot rows, collected down to the newest ten: the VM steps of the costliest collection writer turn, and the snapshots left.
pub(crate) async fn collection_turn_steps(snapshots: i64) -> (u64, usize) {
    let fixture = open_test_store(Backend::Sqlite).await.expect("store");
    let store = &fixture.store;
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let generations: Vec<i64> = (1..=snapshots).collect();
    for page in generations.chunks(500) {
        let page = page.to_vec();
        write(store, |transaction| async move {
            let now = transaction.now;
            let mut parameters: Vec<Parameter> = vec![Parameter::Id(location), Parameter::Time(now)];
            let mut rows: Vec<String> = Vec::with_capacity(page.len());
            for generation in page {
                parameters.extend([Parameter::Id(Uuid::now_v7()), Parameter::Integer(generation)]);
                rows.push(format!(
                    "(${},$1,'development',${},FALSE,'environment','0.0.0','manifest',$2)",
                    parameters.len() - 1,
                    parameters.len()
                ));
            }
            query(
                transaction,
                &format!(
                    "INSERT INTO sqb_snapshots (snapshot_id,location_id,target,generation,git_dirty,environment_hash,sqb_version,manifest_digest,published_at) VALUES {}",
                    rows.join(",")
                ),
                parameters,
            )
            .await
        })
        .await
        .expect("store snapshots");
    }
    let (_, (_, steps)) = costliest_writer_turn(async {
        prune_snapshots(store, SnapshotRetention::count(10).expect("retention"))
            .await
            .expect("collect")
    })
    .await;
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, left) = query(transaction, "SELECT snapshot_id FROM sqb_snapshots", vec![])
        .await
        .expect("left");
    commit(transaction).await.expect("commit");
    close_test_store(fixture).await;
    (steps, left.len())
}

/// A model node with `definition` and its raw and compiled SQL.
pub(crate) fn model(
    definition: serde_json::Value,
    (raw_sql, compiled_sql): (&str, &str),
) -> SnapshotNode {
    SnapshotNode {
        kind: "model".into(),
        definition,
        raw_sql: Some(raw_sql.into()),
        compiled_sql: Some(compiled_sql.into()),
        python_source: None,
    }
}

use dagnet_server::platform::models::SnapshotRecord;
