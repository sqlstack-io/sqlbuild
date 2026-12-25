//! Real stored evidence never substitutes observation clocks for consumed inputs.

use serde_json::{Value, json};
use std::cell::Cell;
use uuid::Uuid;

use sqlbuild_core::fingerprint_identity::main::recorded_model_local_hash::recorded_model_local_hash;

use crate::control_store::tests::store_helpers::analyze_fixture;
use crate::node_states::models::{NodeState, NodeStatesRecord};
use crate::runs::tests::helpers::{request, request_run, snapshot};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotInput;
use crate::snapshots::models::SnapshotNode;
use crate::warehouse_metadata::_helpers::fingerprint_reads::latest_statement;
use crate::warehouse_metadata::main::{
    ingest::ingest_catalog::ingest_catalog, ingest::ingest_fingerprints::ingest_fingerprints,
    ingest::ingest_source_freshness::ingest_source_freshness,
    person_reads::read_person_node_status::read_person_node_status,
};
use crate::warehouse_metadata::models::{
    CatalogNodeRecord, FingerprintQuery, MetadataBatch, NodeStatusQuery,
};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use dagnet_store::store::testing::STATEMENTS;

/// An audit on a column whose quoted name holds the `:` its key joins parts with.
const AUDIT_ON_COLON_COLUMN: &str = "audit:not_null:model:orders:a:b";
/// A cold listing's authorization statements: its clock read, the authorized node keys, the principal, its roles and the current snapshot.
const LISTING_AUTHORIZATION_STATEMENTS: usize = 5;
/// A cold listing's view statements: its clock read, the current snapshot again, node definitions, latest attempts, check counts, newest source observations and the changed build.
const LISTING_VIEW_STATEMENTS: usize = 7;
/// Statements a cold node-list cache issues besides one build read per 100 nodes; the last is the second namespace shape's build read.
const WIDE_LISTING_FIXED_STATEMENTS: usize =
    LISTING_AUTHORIZATION_STATEMENTS + LISTING_VIEW_STATEMENTS + 1;

/// A new server's node list with each node's state read beside it, as a person sees it, so every listing reads the store.
async fn list_person_catalog_nodes(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    scope: (Uuid, &str),
    default_role: DefaultRole,
) -> Result<Vec<CatalogNodeRecord>, ControlError> {
    let (cache, _) = dagnet_server::node_states::main::start_node_states::start_node_states::<
        crate::runs::models::SqlRunHost,
    >(store, &tokio::sync::broadcast::channel(1).0);
    let listing =
        dagnet_server::node_states::main::list_person_catalog_nodes::list_person_catalog_nodes::<
            crate::authorization::models::Action,
            crate::runs::models::SqlRunHost,
        >(&cache, credentials, scope, default_role)
        .await?;
    let states =
        dagnet_server::node_states::main::read_person_node_states::read_person_node_states::<
            crate::authorization::models::Action,
            crate::runs::models::SqlRunHost,
        >(&cache, credentials, scope, default_role)
        .await?;
    let mut states: std::collections::BTreeMap<String, NodeState> =
        serde_json::from_slice::<NodeStatesRecord>(&states.body)
            .expect("node states JSON")
            .states;
    let records: Vec<CatalogNodeRecord> =
        serde_json::from_slice(&listing.body).expect("node list JSON");
    Ok(records
        .into_iter()
        .map(|record| {
            let state: NodeState = states.remove(&record.node_key).unwrap_or_default();
            CatalogNodeRecord {
                last_build: state.last_build,
                last_outcome: state.last_outcome,
                definition_changed: state.definition_changed,
                checks: state.checks,
                ..record
            }
        })
        .collect())
}

/// Every node's state as a new server reads it for a person.
async fn node_states(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    location: Uuid,
) -> std::collections::BTreeMap<String, NodeState> {
    let (cache, _) = dagnet_server::node_states::main::start_node_states::start_node_states::<
        crate::runs::models::SqlRunHost,
    >(store, &tokio::sync::broadcast::channel(1).0);
    let states =
        dagnet_server::node_states::main::read_person_node_states::read_person_node_states::<
            crate::authorization::models::Action,
            crate::runs::models::SqlRunHost,
        >(
            &cache,
            credentials,
            (location, "development"),
            DefaultRole::None,
        )
        .await
        .expect("node states");
    serde_json::from_slice::<NodeStatesRecord>(&states.body)
        .expect("node states JSON")
        .states
}

pub(crate) async fn node_status_reads(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location, session_id): (Uuid, Uuid),
) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration");
    let data: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("node_status.json")).expect("fixture"),
    )
    .expect("status inputs");
    let mut input = snapshot(location);
    input.generation = 2;
    input.nodes.insert("model:orders".into(), SnapshotNode {
        kind: "model".into(),
        definition: json!({"name":"orders","destination":{"database":null,"schema":"main","name":"orders"},
            "planner_identity":{"local_hash":data["model_local_hash"]},"deps":["source:raw_orders"]}),
        raw_sql: None, compiled_sql: None, python_source: None,
    });
    input.nodes.insert(
        "source:raw_orders".into(),
        SnapshotNode {
            kind: "source".into(),
            definition: json!({"name":"raw_orders","database":null,"schema":"main","table":"raw_orders",
                "columns":[{"name":"order_id","type":"INTEGER","description":"One order"},{"name":"note","type":null,"description":null}],
                "entry":{"freshness":{"strategy":"max_column","age_policy":{"warn_after":"1h","error_after":null}}}}),
            raw_sql: None,
            compiled_sql: None,
            python_source: None,
        },
    );
    input.nodes.insert(
        AUDIT_ON_COLON_COLUMN.into(),
        SnapshotNode {
            kind: "audit".into(),
            definition: json!({"name":"not_null","deps":["model:orders"],
            "target":{"kind":"model","name":"orders","column":"a:b"}}),
            raw_sql: None,
            compiled_sql: None,
            python_source: None,
        },
    );
    input.nodes.insert(
        "udf:orders".into(),
        SnapshotNode {
            kind: "udf".into(),
            definition: data["same_named_function"].clone(),
            raw_sql: None,
            compiled_sql: Some("23".into()),
            python_source: None,
        },
    );
    input.documents.insert(
        "columns".into(),
        json!({"model:orders": {"ORDER_ID": {"expression_range": [0, 1], "description": "The order's key"}},
            "descriptions": {"model:orders": "One row per order"}}),
    );
    let published = publish_snapshot(store, &input)
        .await
        .expect("identity snapshot");
    let declared = |node_key: &str| {
        let options = NodeStatusQuery {
            node_key: node_key.into(),
        };
        async move {
            let status = read_person_node_status(
                store,
                credentials,
                (location, "development", &options),
                DefaultRole::None,
            )
            .await
            .expect("declared columns")
            .expect("current node");
            json!([status.declared_columns, status.description])
        }
    };
    assert_eq!(
        (
            declared("source:raw_orders").await,
            declared("model:orders").await
        ),
        (
            json!([[{"name": "order_id", "data_type": "INTEGER", "description": "One order"},
                {"name": "note", "data_type": null, "description": null}], null]),
            json!([[{"name": "ORDER_ID", "data_type": null, "description": "The order's key"}], "One row per order"])
        ),
        "a source declares its columns in its definition, a model its descriptions in the columns document"
    );
    let options = NodeStatusQuery {
        node_key: "model:orders".into(),
    };
    let initial = json!(
        read_person_node_status(
            store,
            credentials,
            (location, "development", &options),
            DefaultRole::None
        )
        .await
        .expect("legacy build")
    );
    assert_eq!(initial["definition"]["status"], "unavailable");
    assert_eq!(initial["physical"]["status"], "unavailable");
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("fingerprint_lookup.json")).expect("build fixture"),
    )
    .expect("build inputs");
    let mut record = fixture["record"].clone();
    let mut metadata = data["model_metadata"].clone();
    metadata["audit_gate"] = json!({"run_id":"audit-run","outcome":"passed"});
    metadata["migration_fingerprint"] = json!("migration-v1");
    metadata["declared_columns_hash"] = json!("columns-v1");
    record["metadata_json"] = json!(metadata.to_string());
    record["event_id"] = json!("orders-model-identity");
    record["ts"] = json!("2026-01-05T10:00:00Z");
    let batch: MetadataBatch = serde_json::from_value(
        json!({"kind":"fingerprints","session_id":session_id,"generation":2,"records":[record]}),
    )
    .expect("model build");
    ingest_fingerprints(store, (location, "development"), &batch)
        .await
        .expect("build ingestion");
    let before = json!(
        read_person_node_status(
            store,
            credentials,
            (location, "development", &options),
            DefaultRole::None
        )
        .await
        .expect("matched definition without catalog")
    );
    assert_eq!(
        before["definition"],
        json!({"status":"matched","local_hash":data["model_local_hash"]})
    );
    assert_eq!(before["physical"]["status"], "unavailable");
    let catalog: MetadataBatch = serde_json::from_value(json!({"kind":"catalog","session_id":session_id,"generation":2,"records":[data["physical"]],
        "scan":{"scan_id":Uuid::now_v7(),"location":{"database":null,"schema":"main"},"complete":false}})).expect("catalog page");
    ingest_catalog(store, (location, "development"), &catalog)
        .await
        .expect("physical evidence");
    let freshness: MetadataBatch = serde_json::from_value(
        json!({"kind":"source_freshness","session_id":session_id,"generation":2,"records":[data["freshness"]]}),
    )
    .expect("newer source observation");
    assert!(
        serde_json::from_value::<chrono::DateTime<chrono::Utc>>(
            freshness.records[0]["observed_at"].clone()
        )
        .expect("observed_at")
            > serde_json::from_value::<chrono::DateTime<chrono::Utc>>(
                batch.records[0]["ts"].clone()
            )
            .expect("ts")
    );
    ingest_source_freshness(store, (location, "development"), &freshness)
        .await
        .expect("source observation");
    assert_eq!(
        json!(
            node_states(store, credentials, location).await["source:raw_orders"].source_freshness
        ),
        json!({"status": null, "loaded_at": null, "checked_at": data["freshness"]["observed_at"],
            "warn_after_seconds": 3600, "error_after_seconds": null}),
        "a source's state carries its newest observation; an integer version has no load time to judge"
    );
    let after = json!(
        read_person_node_status(
            store,
            credentials,
            (location, "development", &options),
            DefaultRole::None
        )
        .await
        .expect("independent evidence")
    );
    assert_eq!(after["physical"]["status"], "observed");
    assert_eq!(after["physical"]["observation"]["record"], data["physical"]);
    assert_eq!(after["definition"], before["definition"]);
    assert_eq!(after["source_data"], before["source_data"]);
    assert_eq!(
        after["source_data"],
        json!({"status":"unknown","reason":"consumed-input provenance is not recorded"})
    );
    let mut function_batch = batch.clone();
    function_batch.records[0]["node_type"] = json!("udf");
    function_batch.records[0]["event_id"] = json!("orders-function-build");
    function_batch.records[0]["run_id"] = json!("orders-function-run");
    ingest_fingerprints(store, (location, "development"), &function_batch)
        .await
        .expect("same-named function build");
    let function_status = json!(
        read_person_node_status(
            store,
            credentials,
            (
                location,
                "development",
                &NodeStatusQuery {
                    node_key: "udf:orders".into()
                }
            ),
            DefaultRole::None
        )
        .await
        .expect("function namespace")
    );
    assert_eq!(function_status["physical"]["status"], "unavailable");
    assert_eq!(function_status["definition"]["status"], "unavailable");
    assert_eq!(function_status["build"]["run_id"], "orders-function-run");
    assert_eq!(function_status["source_data"], after["source_data"]);
    let mut changed = batch.clone();
    metadata["config"]["lookback"] = json!("7d");
    changed.records[0]["metadata_json"] = json!(metadata.to_string());
    changed.records[0]["event_id"] = json!("orders-config-changed");
    changed.records[0]["ts"] = json!(
        serde_json::from_value::<chrono::DateTime<chrono::Utc>>(changed.records[0]["ts"].clone())
            .expect("ts")
            + chrono::Duration::days(1)
    );
    ingest_fingerprints(store, (location, "development"), &changed)
        .await
        .expect("config-only build");
    let changed_status = json!(
        read_person_node_status(
            store,
            credentials,
            (location, "development", &options),
            DefaultRole::None
        )
        .await
        .expect("config comparison")
    );
    assert_eq!(changed_status["definition"]["status"], "changed");
    assert_eq!(
        changed_status["definition"]["current_local_hash"],
        data["model_local_hash"]
    );
    assert_ne!(
        changed_status["definition"]["recorded_local_hash"],
        data["model_local_hash"]
    );
    assert_eq!(changed_status["source_data"], after["source_data"]);
    assert!(!changed_status.to_string().contains("metadata_json"));
    let listed: Vec<Value> = list_person_catalog_nodes(
        store,
        credentials,
        (location, "development"),
        DefaultRole::None,
    )
    .await
    .expect("catalog nodes")
    .into_iter()
    .map(|node| json!(node))
    .collect();
    let listed_node = |key: &str| {
        listed
            .iter()
            .find(|node| node["node_key"] == key)
            .cloned()
            .unwrap_or_else(|| panic!("{key} listed"))
    };
    let orders = listed_node("model:orders");
    assert_eq!(
        orders["last_build"]["observed_at"],
        json!(changed.records[0]["ts"]),
        "the newest build of the model wins"
    );
    assert_eq!(orders["last_build"]["run_id"], batch.records[0]["run_id"]);
    assert_eq!(
        orders["relation"],
        json!({"database": null, "schema": "main", "name": "orders"})
    );
    assert_eq!(orders["dependencies"], json!(["source:raw_orders"]));
    assert_eq!(
        (
            orders["target"].clone(),
            listed_node(AUDIT_ON_COLON_COLUMN)["target"].clone()
        ),
        (
            json!(null),
            json!({"kind": "model", "name": "orders", "column": "a:b"})
        ),
        "an audit lists its node and column whole, though its key joins them with ':'"
    );
    assert!(
        orders
            .as_object()
            .is_some_and(|node| node.contains_key("target")),
        "a node without a target lists it as null, which tells the UI the server lists targets"
    );
    assert_eq!(
        orders["definition_changed"], true,
        "the listing compares definitions like the node status"
    );
    assert_eq!(
        orders["last_outcome"],
        json!({"status": "success", "at": changed.records[0]["ts"], "run_id": null, "job_key": null}),
        "a build outside the scheduler is a success"
    );
    assert_eq!(
        listed_node("udf:orders")["last_build"]["run_id"],
        "orders-function-run",
        "a same-named function keeps its own build"
    );
    assert!(
        listed
            .iter()
            .filter(|node| node["relation"].is_null())
            .all(|node| node["last_build"].is_null())
    );
    assert!(!json!(listed).to_string().contains("metadata_json"));
    listing_ignores_build_history(store, credentials, (location, &listed)).await;
    listing_reports_scheduler_attempts(
        store,
        credentials,
        (location, published.snapshot_id),
        serde_json::from_value(changed.records[0]["ts"].clone()).expect("build time"),
    )
    .await;
    listing_wide_targets_reads_a_hundred_nodes_per_statement(
        store,
        credentials,
        (location, input.clone()),
    )
    .await;
    fingerprint_scheme_change_reads(store, credentials, (location, session_id), input.clone())
        .await;
    assert!(matches!(
        read_person_node_status(
            store,
            credentials,
            (location, "preview", &options),
            DefaultRole::None
        )
        .await,
        Err(ControlError::Denied { .. })
    ));
    assert!(
        read_person_node_status(
            store,
            credentials,
            (
                location,
                "development",
                &NodeStatusQuery {
                    node_key: "model:unlisted".into()
                }
            ),
            DefaultRole::None
        )
        .await
        .expect("unknown node")
        .is_none()
    );
}

/// The index every newest-build read seeks.
const LATEST_BUILD_INDEX: &str = "sqb_fingerprint_node_latest";
/// Plan steps that read a node's build history whole: scans of either fingerprint alias, and any sort, which the index's `observed_at DESC, event_id DESC` order makes unnecessary for the newest build.
const HISTORY_SCANS: [&str; 6] = [
    "SCAN f",
    "SCAN g",
    "TEMP B-TREE",
    "Seq Scan on sqb_warehouse_fingerprints",
    "Bitmap Heap Scan",
    "Sort",
];

/// Nodes in the listing's widest newest-build statement.
const CHUNK_NODES: usize = 100;
/// The target whose nodes give the widest statement its own build history, apart from the listed target's.
const CHUNK_TARGET: &str = "history-chunk";

/// Older builds copied 200,000 times over must not change the listing, and the newest-build read must seek its index rather than scan them, both for one node and for a full chunk of nodes.
async fn listing_ignores_build_history(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location, listed): (Uuid, &[Value]),
) {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT event_id FROM sqb_warehouse_fingerprints WHERE location_id=$1 AND target='development'",
        vec![Parameter::Id(location)],
    )
    .await
    .expect("current builds");
    let templates: Vec<Uuid> = rows
        .iter()
        .map(|row| serde_json::from_value(row["event_id"].clone()).expect("event id"))
        .collect();
    commit(transaction).await.expect("read templates");
    seed_older_builds(
        store,
        "development",
        templates.iter().map(|id| (*id, None)).collect(),
    )
    .await;
    let relisted: Vec<Value> = list_person_catalog_nodes(
        store,
        credentials,
        (location, "development"),
        DefaultRole::None,
    )
    .await
    .expect("catalog nodes over a long history")
    .into_iter()
    .map(|node| json!(node))
    .collect();
    assert_eq!(relisted, listed, "older builds never replace the newest");
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT node_type,node_name,target_database,target_schema,target_name \
         FROM sqb_warehouse_fingerprints WHERE event_id=$1",
        vec![Parameter::Id(templates[0])],
    )
    .await
    .expect("a current build");
    let column = |name: &str| rows[0][name].as_str().map(str::to_owned);
    let node = FingerprintQuery {
        node_type: column("node_type").expect("node type"),
        node_name: column("node_name").expect("node name"),
        database: column("target_database"),
        schema: column("target_schema"),
        name: column("target_name"),
    };
    let chunk: Vec<FingerprintQuery> = (0..CHUNK_NODES)
        .map(|index| FingerprintQuery {
            node_name: format!("{}_{index}", node.node_name),
            ..node.clone()
        })
        .collect();
    commit(transaction).await.expect("read current build");
    seed_older_builds(
        store,
        CHUNK_TARGET,
        chunk
            .iter()
            .map(|node| (templates[0], Some(node.node_name.clone())))
            .collect(),
    )
    .await;
    analyze_fixture(store, "sqb_warehouse_fingerprints").await;
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let shape = [
        node.database.is_some(),
        node.schema.is_some(),
        node.name.is_some(),
    ];
    let transaction = assert_seeks_latest_build(
        transaction,
        latest_statement((location, "development"), &[(0, &node)], shape).expect("statement"),
        "one node",
    )
    .await;
    let positioned: Vec<(usize, &FingerprintQuery)> = chunk.iter().enumerate().collect();
    let transaction = assert_seeks_latest_build(
        transaction,
        latest_statement((location, CHUNK_TARGET), &positioned, shape).expect("statement"),
        "a full chunk of nodes",
    )
    .await;
    commit(transaction).await.expect("commit");
}

/// Load each history in one fixture transaction. Committing every batch forces hundreds of durable writes before the read under test.
async fn seed_older_builds(
    store: &ControlStore,
    target: &'static str,
    templates: Vec<(Uuid, Option<String>)>,
) {
    use dagnet_store::store::testing::{postgres_query, sqlite_query};

    let copies = 200_000 / templates.len();
    let batches = templates
        .into_iter()
        .flat_map(move |(template, node_name)| {
            (0..copies).step_by(1_000).map(move |first| {
                history_batch(
                    template,
                    (target, node_name.as_deref()),
                    first..copies.min(first + 1_000),
                )
            })
        });
    let ControlStore::Postgres(postgres) = store else {
        let ControlStore::Sqlite(sqlite) = store else {
            unreachable!()
        };
        let path = sqlite.path.clone();
        tokio::task::spawn_blocking(move || {
            let mut db = rusqlite::Connection::open(path).expect("fixture database");
            db.execute_batch("PRAGMA foreign_keys=ON")
                .expect("foreign keys");
            let transaction = db.transaction().expect("begin history");
            for (sql, parameters) in batches {
                sqlite_query(&transaction, &sql, &parameters).expect("older build history");
            }
            transaction.commit().expect("commit history");
        })
        .await
        .expect("join history setup");
        return;
    };
    let mut transaction = postgres.pool.begin().await.expect("begin history");
    for (sql, parameters) in batches {
        postgres_query(&mut transaction, &sql, parameters)
            .await
            .expect("older build history");
    }
    transaction.commit().await.expect("commit history");
}

/// Copy the template as older builds a second apart from 2025.
fn history_batch(
    template: Uuid,
    (target, node_name): (&str, Option<&str>),
    copies: std::ops::Range<usize>,
) -> (String, Vec<Parameter>) {
    let oldest = chrono::DateTime::parse_from_rfc3339("2025-01-01T00:00:00Z")
        .expect("history start")
        .to_utc();
    let mut parameters = vec![
        Parameter::Id(template),
        Parameter::Text(target.into()),
        Parameter::OptionalText(node_name.map(str::to_owned)),
    ];
    let mut values: Vec<String> = Vec::new();
    for copy in copies {
        values.push(format!(
            "(${},${},${})",
            parameters.len() + 1,
            parameters.len() + 2,
            parameters.len() + 3
        ));
        parameters.push(Parameter::Id(Uuid::now_v7()));
        parameters.push(Parameter::Text(format!(
            "history-{template}-{target}-{}-{copy}",
            node_name.unwrap_or_default()
        )));
        parameters.push(Parameter::Time(
            oldest + chrono::Duration::seconds(i64::try_from(copy).expect("seconds")),
        ));
    }
    (
        format!(
            "INSERT INTO sqb_warehouse_fingerprints (event_id,source_event_id,observed_at,location_id,target, \
                   definition_text_hash,record_json,received_at,state_database,state_schema,node_type,node_name, \
                   target_database,target_schema,target_name) \
                 SELECT history.column1,history.column2,history.column3,location_id,$2,definition_text_hash, \
                   record_json,received_at,state_database,state_schema,node_type,COALESCE($3,node_name), \
                   target_database,target_schema,target_name \
                 FROM (VALUES {}) AS history, sqb_warehouse_fingerprints WHERE event_id=$1",
            values.join(",")
        ),
        parameters,
    )
}

/// Plans a newest-build `statement` and asserts it seeks the latest-build index in build order, never scanning or sorting the build history.
async fn assert_seeks_latest_build(
    transaction: ControlTransaction,
    (statement, parameters): (String, Vec<Parameter>),
    reading: &str,
) -> ControlTransaction {
    let explain = ["EXPLAIN QUERY PLAN ", "EXPLAIN "][usize::from(transaction.is_postgres())];
    let (transaction, plan) = query(transaction, &format!("{explain}{statement}"), parameters)
        .await
        .expect("plan");
    let plan: String = plan
        .iter()
        .filter_map(|row| row.get("detail").or_else(|| row.get("QUERY PLAN")))
        .filter_map(Value::as_str)
        .collect::<Vec<&str>>()
        .join("\n");
    assert_eq!(
        (
            plan.contains(LATEST_BUILD_INDEX),
            HISTORY_SCANS
                .iter()
                .filter(|scan| plan.contains(*scan))
                .count()
        ),
        (true, 0),
        "the newest-build read of {reading} must seek {LATEST_BUILD_INDEX} in build order, never scan or sort the history: {plan}"
    );
    transaction
}

/// A failed scheduler attempt replaces the outcome, with its run's job, only when it ended after the newest build, and stays after quicker runs.
async fn listing_reports_scheduler_attempts(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location, snapshot_id): (Uuid, Uuid),
    built_at: chrono::DateTime<chrono::Utc>,
) {
    let outcome = || async {
        let listed = list_person_catalog_nodes(
            store,
            credentials,
            (location, "development"),
            DefaultRole::None,
        )
        .await
        .expect("catalog nodes");
        let orders = listed
            .into_iter()
            .find(|node| node.node_key == "model:orders")
            .expect("orders listed");
        json!(orders.last_outcome)
    };
    for (id, ended_at, expected) in [
        (
            0x0f01,
            built_at - chrono::Duration::hours(1),
            json!({"status": "success", "at": built_at, "run_id": null, "job_key": null}),
        ),
        (
            0x0f02,
            built_at + chrono::Duration::hours(1),
            json!({"status": "failed", "at": built_at + chrono::Duration::hours(1),
                "run_id": Uuid::from_u128(0x0f02), "job_key": "nightly_orders"}),
        ),
    ] {
        let run = request((location, snapshot_id), id, 0, &["model:orders"]);
        request_run(store, &run).await.expect("queue attempt");
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_run_nodes SET status='failed',started_at=$1,ended_at=$2,finished_storage_id=$3 WHERE run_id=$4",
            vec![
                Parameter::Time(ended_at - chrono::Duration::minutes(5)),
                Parameter::Time(ended_at),
                Parameter::Integer(i64::try_from(id).expect("storage id")),
                Parameter::Id(run.run_id),
            ],
        )
        .await
        .expect("finish attempt");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET status='failed',job_key='nightly_orders' WHERE run_id=$1",
            vec![Parameter::Id(run.run_id)],
        )
        .await
        .expect("fail run");
        commit(transaction).await.expect("commit attempt");
        assert_eq!(outcome().await, expected, "attempt ending at {ended_at}");
    }
    for id in 0x0f10..0x0f10 + 25 {
        request_run(
            store,
            &request((location, snapshot_id), id, 0, &["customers"]),
        )
        .await
        .expect("newer run of another node");
    }
    assert_eq!(
        outcome().await,
        json!({"status": "failed", "at": built_at + chrono::Duration::hours(1),
            "run_id": Uuid::from_u128(0x0f02), "job_key": "nightly_orders"}),
        "a failure stays reported after more than 25 newer runs"
    );
}

/// Three thousand nodes, half in a named database, keep their own builds and are read 100 per statement, so statements grow linearly with the nodes.
async fn listing_wide_targets_reads_a_hundred_nodes_per_statement(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location, mut input): (Uuid, SnapshotInput),
) {
    let names: Vec<String> = (0..3_000).map(|index| format!("wide_{index:04}")).collect();
    for (first, size) in [(0, 1_000), (1_000, names.len())] {
        let statements = list_wide_target(
            store,
            credentials,
            (location, &mut input),
            (&names, first, size),
        )
        .await;
        assert!(
            statements <= size.div_ceil(100) + WIDE_LISTING_FIXED_STATEMENTS,
            "listing {size} nodes issued {statements} store statements; builds must be read 100 or more nodes per statement"
        );
    }
}

/// Add `names[first..size]` with one build each; return the statements one listing issues.
async fn list_wide_target(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location, input): (Uuid, &mut SnapshotInput),
    (names, first, size): (&[String], usize, usize),
) -> usize {
    let database = |index: usize| (index % 2 == 1).then(|| "analytics_db".to_owned());
    let built_at = |index: usize| {
        chrono::DateTime::parse_from_rfc3339("2026-02-01T00:00:00Z")
            .expect("build start")
            .to_utc()
            + chrono::Duration::seconds(i64::try_from(index).expect("seconds"))
    };
    for (index, name) in names.iter().enumerate().take(size).skip(first) {
        input.nodes.insert(format!("model:{name}"), SnapshotNode {
            kind: "model".into(),
            definition: json!({"name":name,"destination":{"database":database(index),"schema":"main","name":name}}),
            raw_sql: None,
            compiled_sql: None,
            python_source: None,
        });
    }
    input.generation += 1;
    publish_snapshot(store, input).await.expect("wide snapshot");
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (mut transaction, rows) = query(
        transaction,
        "SELECT event_id,record_json ->> 'run_id' AS run_id FROM sqb_warehouse_fingerprints \
         WHERE location_id=$1 AND target='development' AND node_type='model' AND node_name='orders' \
         AND target_database IS NULL AND target_schema='main' AND target_name='orders' LIMIT 1",
        vec![Parameter::Id(location)],
    )
    .await
    .expect("template build");
    let template: Uuid = serde_json::from_value(rows[0]["event_id"].clone()).expect("event id");
    for (chunk_index, chunk) in names[first..size].chunks(300).enumerate() {
        let mut parameters = vec![Parameter::Id(template)];
        let mut values: Vec<String> = Vec::new();
        for (offset, name) in chunk.iter().enumerate() {
            let index = first + chunk_index * 300 + offset;
            values.push(format!(
                "(${},${},${},${},${})",
                parameters.len() + 1,
                parameters.len() + 2,
                parameters.len() + 3,
                parameters.len() + 4,
                parameters.len() + 5
            ));
            parameters.push(Parameter::Id(Uuid::now_v7()));
            parameters.push(Parameter::Text(format!("wide-{name}")));
            parameters.push(Parameter::Text(name.clone()));
            parameters.push(Parameter::Time(built_at(index)));
            parameters.push(Parameter::OptionalText(database(index)));
        }
        (transaction, _) = query(
            transaction,
            &format!(
                "INSERT INTO sqb_warehouse_fingerprints (event_id,source_event_id,node_name,target_name,location_id,target, \
                   observed_at,target_database,definition_text_hash,record_json,received_at,state_database,state_schema, \
                   node_type,target_schema) \
                 SELECT wide.column1,wide.column2,wide.column3,wide.column3,location_id,target,wide.column4,wide.column5, \
                   definition_text_hash,record_json,received_at,state_database,state_schema,node_type,target_schema \
                 FROM (VALUES {}) AS wide, sqb_warehouse_fingerprints WHERE event_id=$1",
                values.join(",")
            ),
            parameters,
        )
        .await
        .expect("wide builds");
    }
    commit(transaction).await.expect("commit builds");
    let listed = list_person_catalog_nodes(
        store,
        credentials,
        (location, "development"),
        DefaultRole::None,
    )
    .await
    .expect("wide catalog");
    let builds: std::collections::BTreeMap<&str, _> = listed
        .iter()
        .map(|node| (node.node_key.as_str(), node.last_build.as_ref()))
        .collect();
    let built = names[..size]
        .iter()
        .enumerate()
        .filter(|(index, name)| {
            builds
                .get(format!("model:{name}").as_str())
                .copied()
                .flatten()
                .is_some_and(|build| {
                    build.observed_at == built_at(*index)
                        && json!(build.run_id) == rows[0]["run_id"]
                })
        })
        .count();
    assert_eq!(built, size, "every wide node keeps its own build");
    let (cache, _) = dagnet_server::node_states::main::start_node_states::start_node_states::<
        crate::runs::models::SqlRunHost,
    >(store, &tokio::sync::broadcast::channel(1).0);
    STATEMENTS
        .scope(Cell::new(0), async {
            dagnet_server::node_states::main::list_person_catalog_nodes::list_person_catalog_nodes::<crate::authorization::models::Action, crate::runs::models::SqlRunHost>(
                &cache,
                credentials,
                (location, "development"),
                DefaultRole::None,
            )
            .await
            .expect("counted wide catalog");
            STATEMENTS.with(Cell::get)
        })
        .await
}

/// A build recorded under an earlier fingerprint scheme reads as unchanged until its SQL changes.
async fn fingerprint_scheme_change_reads(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location, session_id): (Uuid, Uuid),
    input: SnapshotInput,
) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration");
    let data: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("fingerprint_scheme_change.json")).expect("fixture"),
    )
    .expect("scheme change inputs");
    let text = |key: &str| data[key].as_str().expect(key).to_owned();
    let metadata: String = data["metadata"].to_string();
    let current_hash: String = recorded_model_local_hash(
        &sqlbabel_fingerprint::query_fingerprint(
            &text("definition"),
            sqlbabel_fingerprint::FingerprintDialect::DuckDB,
        )
        .expect("current fingerprint"),
        &metadata,
    )
    .expect("current local hash");
    let with_dialect: Value = json!({"local_hash": current_hash, "dialect": data["dialect"]});
    let without_dialect: Value = json!({"local_hash": current_hash});
    let publish = |identity: &Value, generation: i64| {
        let mut input = input.clone();
        input.generation = generation;
        input.nodes.insert("model:scheme_orders".into(), SnapshotNode {
            kind: "model".into(),
            definition: json!({"name":"scheme_orders","destination":{"database":null,"schema":"main","name":"scheme_orders"},
                "planner_identity":identity,"deps":[]}),
            raw_sql: None, compiled_sql: None, python_source: None,
        });
        input
    };
    publish_snapshot(store, &publish(&with_dialect, 50))
        .await
        .expect("snapshot with dialect");
    let build = |generation: i64, event: &str, definition: &str, ts: &str| -> MetadataBatch {
        serde_json::from_value(json!({"kind":"fingerprints","session_id":session_id,"generation":generation,"records":[{
            "event_id": event, "state_database": null, "state_schema": "build_history", "node_type": "model",
            "node_name": "scheme_orders", "target_database": null, "target_schema": "main", "target_name": "scheme_orders",
            "run_id": event, "definition_hash": data["old_scheme_hash"], "version_hash": "scheme-version",
            "schema_fingerprint": "scheme-schema", "definition": definition, "metadata_json": metadata, "ts": ts}]}))
        .expect("scheme build")
    };
    ingest_fingerprints(
        store,
        (location, "development"),
        &build(
            50,
            "scheme-built",
            &text("definition"),
            "2026-01-06T10:00:00Z",
        ),
    )
    .await
    .expect("pre-upgrade build");
    let options = NodeStatusQuery {
        node_key: "model:scheme_orders".into(),
    };
    let status = || async {
        let status = json!(
            read_person_node_status(
                store,
                credentials,
                (location, "development", &options),
                DefaultRole::None
            )
            .await
            .expect("scheme status")
        );
        let listed = list_person_catalog_nodes(
            store,
            credentials,
            (location, "development"),
            DefaultRole::None,
        )
        .await
        .expect("scheme listing")
        .into_iter()
        .map(|node| json!(node))
        .find(|node| node["node_key"] == "model:scheme_orders")
        .expect("scheme node listed");
        (
            status["definition"]["status"].clone(),
            listed["definition_changed"].clone(),
        )
    };
    assert_eq!(
        status().await,
        (json!("matched"), json!(false)),
        "the recorded SQL fingerprints like the current SQL under the snapshot's dialect"
    );
    publish_snapshot(store, &publish(&without_dialect, 51))
        .await
        .expect("snapshot without dialect");
    assert_eq!(
        status().await,
        (json!("changed"), json!(true)),
        "without a dialect the recorded hash is compared as stored"
    );
    publish_snapshot(store, &publish(&with_dialect, 52))
        .await
        .expect("snapshot with dialect again");
    ingest_fingerprints(
        store,
        (location, "development"),
        &build(
            52,
            "scheme-edited",
            &text("edited_definition"),
            "2026-01-07T10:00:00Z",
        ),
    )
    .await
    .expect("build of edited SQL");
    assert_eq!(
        status().await,
        (json!("changed"), json!(true)),
        "a recorded build of different SQL still reads as changed"
    );
}
