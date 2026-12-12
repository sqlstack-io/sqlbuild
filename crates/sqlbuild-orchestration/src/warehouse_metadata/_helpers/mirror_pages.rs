//! Mirror reads share database scoping and the keyset cursor; previews read each node's newest facts; a reconcile works on one state table's hashed rows in one physical namespace; pruning keeps each namespace's newest builds and check results, a cursor page per writer turn.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde_json::Value;
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;
use uuid::Uuid;

use crate::authorization::models::CurrentSnapshotId;
use crate::platform::constants::LOCATION_RETENTION_DAYS;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::decompress::decompress;
use crate::store::main::query::query;
use crate::store::main::write::write;
use crate::store::models::{ControlStore, ControlTransaction, Parameter};
use crate::store::types::Row;
use crate::warehouse_metadata::constants::{
    AUDIT_NAMESPACE, FINGERPRINT_NAMESPACE, NAMESPACE_PROBES_PER_STATEMENT,
    PREVIEW_REQUIRED_TABLES, RECORD_HASH_CHARS, STATE_HISTORY_PRUNE_BATCH,
};
use crate::warehouse_metadata::models::{
    CleanSync, PreviewLatestRun, StateHistoryTable, WarehouseCatalogColumn, WarehouseCatalogRecord,
    WarehouseConsumptionRecord, WarehouseFingerprintRecord, WarehouseHistoryKind,
    WarehouseObservationRecord, WarehouseScanToken, WarehouseScanTokenState,
    WarehouseStateLocation,
};
use sqlbuild_state::warehouse_state::models::{StateColumn, StateLocation, StateRelation};

const RELATIONS_SQL: &str = "SELECT record_json FROM sqb_warehouse_catalog \
    WHERE location_id=$1 AND target=$2 ORDER BY state_database, state_schema, event_id";
/// `{body}` is the definition body as hexadecimal text in the transaction's dialect.
const FINGERPRINTS_SQL: &str = "SELECT f.record_json, {body} AS body FROM (SELECT record_json, definition_text_hash, \
    ROW_NUMBER() OVER (PARTITION BY state_database, state_schema, node_type, node_name, target_database, \
    target_schema, target_name ORDER BY observed_at DESC, event_id DESC) AS newest \
    FROM sqb_warehouse_fingerprints WHERE location_id=$1 AND target=$2) f \
    JOIN sqb_source_texts t ON t.text_hash=f.definition_text_hash WHERE f.newest=1 \
    ORDER BY f.record_json ->> 'node_type', f.record_json ->> 'node_name'";
const LATEST_RUNS_SQL: &str = "SELECT record_json FROM (SELECT record_json, ROW_NUMBER() OVER (PARTITION BY \
    state_database, state_schema, record_json ->> 'node_type', record_json ->> 'node_name' \
    ORDER BY observed_at DESC, event_id DESC) AS newest FROM sqb_warehouse_consumption \
    WHERE location_id=$1 AND target=$2 AND record_json ->> 'phase'='succeeded' \
    AND record_json ->> 'run_id' IS NOT NULL) runs WHERE newest=1 \
    ORDER BY record_json ->> 'node_type', record_json ->> 'node_name'";
/// Every consumption row the warehouse still keeps, which complete scans bound.
const CONSUMPTION_SQL: &str = "SELECT record_json FROM sqb_warehouse_consumption \
    WHERE location_id=$1 AND target=$2 ORDER BY observed_at, event_id";
const OBSERVATIONS_SQL: &str = "SELECT record_json FROM (SELECT record_json, kind, node, ROW_NUMBER() OVER \
    (PARTITION BY state_database, state_schema, kind, node ORDER BY observed_at DESC, event_id DESC) AS newest \
    FROM sqb_warehouse_observations WHERE location_id=$1 AND target=$2) observations WHERE newest=1 \
    ORDER BY kind, node";

/// The mirrored tables a preview copy reads; any write to them changes the mirror version.
const MIRROR_TABLES: [&str; 4] = [
    "sqb_warehouse_catalog",
    "sqb_warehouse_fingerprints",
    "sqb_warehouse_consumption",
    "sqb_warehouse_observations",
];
const CURRENT_SNAPSHOT_SQL: &str =
    "SELECT snapshot_id FROM sqb_current_snapshots WHERE location_id=$1 AND target=$2";
/// The newest clean sync of today's location invocation, which moves the copy's `synced_at`; a slow read isn't one.
const NEWEST_CLEAN_SYNC_SQL: &str = "SELECT MAX(occurred_at) AS synced_at FROM recall_events \
    WHERE invocation_id=$1 AND event_type='location_health' AND payload->'report'->>'target'=$2 \
    AND payload->'report'->'health'->>'kind'='warehouse_sync' \
    AND payload->'report'->'health'->>'failure' IS NULL \
    AND payload->'report'->'health'->'read_failure' IS NULL";

/// Adds scope, cursor and page size to the parameters, with the SQL after the caller's conditions.
pub(crate) fn page_tail(
    mut parameters: Vec<Parameter>,
    database: Option<&String>,
    after: (Option<DateTime<Utc>>, Option<Uuid>),
    limit: usize,
) -> (Vec<Parameter>, String) {
    let database = database.map_or("state_database IS NULL".to_owned(), |database| {
        parameters.push(Parameter::Text(database.clone()));
        format!("state_database=${}", parameters.len())
    });
    let after = after
        .0
        .zip(after.1)
        .map_or(String::new(), |(observed_at, event_id)| {
            parameters.extend([Parameter::Time(observed_at), Parameter::Id(event_id)]);
            let position = parameters.len();
            format!(
                " AND (observed_at,event_id)>(${},${position})",
                position - 1
            )
        });
    parameters.push(Parameter::Integer(limit as i64));
    let tail = format!(
        " AND {database}{after} ORDER BY observed_at,event_id LIMIT ${}",
        parameters.len()
    );
    (parameters, tail)
}

pub(crate) fn location(database: Option<String>, schema: String) -> StateLocation {
    StateLocation { database, schema }
}

fn column(column: WarehouseCatalogColumn) -> StateColumn {
    StateColumn {
        name: column.name,
        data_type: column.data_type,
    }
}

pub(crate) fn relation(record: WarehouseCatalogRecord) -> StateRelation {
    StateRelation {
        database: record.state_database,
        schema: record.state_schema,
        name: record.name,
        relation_type: record.relation_type,
        columns: record.columns.into_iter().map(column).collect(),
    }
}

fn scope_parameters((location_id, target): (Uuid, &str)) -> Vec<Parameter> {
    vec![Parameter::Id(location_id), Parameter::Text(target.into())]
}

fn decoded<T: DeserializeOwned>(mut row: Row) -> Result<T, ControlError> {
    serde_json::from_value(row.remove("record_json").unwrap_or(Value::Null))
        .map_err(|error| ControlError::Invalid(format!("invalid mirrored record: {error}")))
}

async fn mirrored<T: DeserializeOwned>(
    transaction: ControlTransaction,
    sql: &str,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<T>), ControlError> {
    let (transaction, rows) = query(transaction, sql, scope_parameters(scope)).await?;
    let mut records: Vec<T> = Vec::with_capacity(rows.len());
    for row in rows {
        records.push(decoded(row)?);
    }
    Ok((transaction, records))
}

/// Every relation of the target's newest complete catalog scans.
pub(crate) async fn preview_relations(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<WarehouseCatalogRecord>), ControlError> {
    mirrored(transaction, RELATIONS_SQL, scope).await
}

/// Each node's newest fingerprint, with its definition restored from the shared text store.
pub(crate) async fn preview_fingerprints(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<WarehouseFingerprintRecord>), ControlError> {
    let sql: String = FINGERPRINTS_SQL.replace("{body}", &transaction.hex_column("t.body"));
    let (transaction, rows) = query(transaction, &sql, scope_parameters(scope)).await?;
    let mut fingerprints: Vec<WarehouseFingerprintRecord> = Vec::with_capacity(rows.len());
    for mut row in rows {
        let body: Vec<u8> = decompress(&row.remove("body").unwrap_or(Value::Null))?;
        let definition: String =
            String::from_utf8(body).map_err(|error| ControlError::Invalid(error.to_string()))?;
        let mut record: Value = row.remove("record_json").unwrap_or(Value::Null);
        if let Value::Object(object) = &mut record {
            object.insert("definition".into(), Value::String(definition));
        }
        fingerprints.push(serde_json::from_value(record).map_err(|error| {
            ControlError::Invalid(format!("invalid mirrored fingerprint: {error}"))
        })?);
    }
    Ok((transaction, fingerprints))
}

/// The mirror version: a digest of the mirrored tables' row counts and newest receipts, the snapshot and today's newest clean sync.
pub(crate) async fn preview_version(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, String), ControlError> {
    let tables: Vec<String> = MIRROR_TABLES
        .iter()
        .map(|table| {
            format!(
                "SELECT '{table}' AS mirror, COUNT(*) AS records, MAX(received_at) AS received_at \
                 FROM {table} WHERE location_id=$1 AND target=$2"
            )
        })
        .collect();
    let (transaction, mirrored) = query(
        transaction,
        &tables.join(" UNION ALL "),
        scope_parameters((location_id, target)),
    )
    .await?;
    let (transaction, snapshot) = query(
        transaction,
        CURRENT_SNAPSHOT_SQL,
        scope_parameters((location_id, target)),
    )
    .await?;
    let today = transaction.now.date_naive();
    let (transaction, synced) = query(
        transaction,
        NEWEST_CLEAN_SYNC_SQL,
        vec![
            Parameter::Text(format!("location/{location_id}/{today}")),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    let mut mirrored: Vec<Row> = mirrored;
    mirrored.sort_by(|left, right| {
        left.get("mirror")
            .map(Value::to_string)
            .cmp(&right.get("mirror").map(Value::to_string))
    });
    let identity: Value = serde_json::json!([mirrored, snapshot, synced]);
    Ok((transaction, sha256_hex(identity.to_string().as_bytes())))
}

/// Each node's newest succeeded build that names its node and run.
pub(crate) async fn preview_latest_runs(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<PreviewLatestRun>), ControlError> {
    let (transaction, consumption): (ControlTransaction, Vec<WarehouseConsumptionRecord>) =
        mirrored(transaction, LATEST_RUNS_SQL, scope).await?;
    let mut runs: Vec<PreviewLatestRun> = Vec::with_capacity(consumption.len());
    for record in consumption {
        if let (Some(node_type), Some(node_name), Some(run_id)) =
            (record.node_type, record.node_name, record.run_id)
        {
            runs.push(PreviewLatestRun {
                state_database: record.state_database,
                state_schema: record.state_schema,
                node_type,
                node_name,
                run_id,
            });
        }
    }
    Ok((transaction, runs))
}

/// Every mirrored consumption row: a build reads the newest executions and any older one by ID.
pub(crate) async fn preview_consumption(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<WarehouseConsumptionRecord>), ControlError> {
    mirrored(transaction, CONSUMPTION_SQL, scope).await
}

/// Each node's newest observation of each kind.
pub(crate) async fn preview_observations(
    transaction: ControlTransaction,
    scope: (Uuid, &str),
) -> Result<(ControlTransaction, Vec<WarehouseObservationRecord>), ControlError> {
    mirrored(transaction, OBSERVATIONS_SQL, scope).await
}

/// When every schema the current snapshot builds into last synced each required table cleanly.
pub(crate) async fn preview_synced_at(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    let (transaction, current) = query(
        transaction,
        "SELECT snapshot_id FROM sqb_current_snapshots WHERE location_id=$1 AND target=$2",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())],
    )
    .await?;
    let current: Option<CurrentSnapshotId> =
        current.into_iter().next().map(decode_row).transpose()?;
    let Some(current) = current else {
        return Ok((transaction, None));
    };
    let nodes = snapshot_nodes(&transaction.store, current.snapshot_id).await?;
    let schemas: BTreeSet<(Option<String>, String)> = nodes
        .values()
        .filter_map(|node| {
            let destination = &node.definition["destination"];
            Some((
                destination["database"].as_str().map(str::to_owned),
                destination["schema"].as_str()?.to_owned(),
            ))
        })
        .collect();
    let today = transaction.now.date_naive();
    let days = 0..=LOCATION_RETENTION_DAYS;
    let invocations: Vec<Parameter> = days
        .map(|day| {
            Parameter::Text(format!(
                "location/{location_id}/{}",
                today - chrono::TimeDelta::days(day)
            ))
        })
        .collect();
    let target_placeholder = invocations.len() + 1;
    let placeholders = Parameter::placeholders(1..=invocations.len());
    let mut parameters = invocations;
    parameters.push(Parameter::Text(target.into()));
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT payload->'report'->'health'->'location'->>'database' AS state_database, \
             payload->'report'->'health'->'location'->>'schema' AS state_schema, \
             payload->'report'->'health'->>'table' AS state_table, MAX(occurred_at) AS synced_at \
             FROM recall_events WHERE invocation_id IN ({placeholders}) AND event_type='location_health' \
             AND payload->'report'->>'target'=${target_placeholder} \
             AND payload->'report'->'health'->>'kind'='warehouse_sync' \
             AND payload->'report'->'health'->>'failure' IS NULL \
             AND payload->'report'->'health'->'read_failure' IS NULL GROUP BY 1, 2, 3"
        ),
        parameters,
    )
    .await?;
    let newest: BTreeMap<(Option<String>, String, String), DateTime<Utc>> = rows
        .into_iter()
        .map(|row| decode_row::<CleanSync>(row).map(clean_sync_entry))
        .collect::<Result<_, _>>()?;
    let mut oldest: Option<DateTime<Utc>> = None;
    for (database, schema) in &schemas {
        for table in PREVIEW_REQUIRED_TABLES {
            let Some(at) = newest.get(&(database.clone(), schema.clone(), table.as_str().into()))
            else {
                return Ok((transaction, None));
            };
            oldest = Some(oldest.map_or(*at, |oldest| oldest.min(*at)));
        }
    }
    Ok((transaction, oldest))
}

fn clean_sync_entry(sync: CleanSync) -> ((Option<String>, String, String), DateTime<Utc>) {
    (
        (sync.state_database, sync.state_schema, sync.state_table),
        sync.synced_at,
    )
}

/// The first 128 bits, in hex, of the SHA-256 of `record`'s JSON as its typed struct writes it, a `WarehouseHistoryRecord` writing its variant's: the same fields in the same order on both sides, whatever order the reader or the wire gave them.
pub(crate) fn record_hash(record: &impl serde::Serialize) -> Result<String, ControlError> {
    let bytes: Vec<u8> =
        serde_json::to_vec(record).map_err(|error| ControlError::Invalid(error.to_string()))?;
    let mut hash: String = sha256_hex(&bytes);
    hash.truncate(RECORD_HASH_CHARS);
    Ok(hash)
}

/// The mirror table a reconcile of `kind` works on; catalog and statistics observations change with every read, so they have no record hashes.
pub(crate) fn reconciled_table(kind: WarehouseHistoryKind) -> Result<&'static str, ControlError> {
    if matches!(
        kind,
        WarehouseHistoryKind::Catalog | WarehouseHistoryKind::Statistics
    ) {
        return Err(ControlError::Invalid(format!(
            "{} observations have no record hashes",
            kind.as_str()
        )));
    }
    Ok(kind.mirror_table())
}

/// The condition and its first parameters that select the location target's rows in `location`.
pub(crate) fn namespace(
    (location_id, target): (Uuid, &str),
    location: &WarehouseStateLocation,
) -> (String, Vec<Parameter>) {
    let mut parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Text(location.schema.clone()),
    ];
    let database = match &location.database {
        Some(database) => {
            parameters.push(Parameter::Text(database.clone()));
            "state_database=$4"
        }
        None => "state_database IS NULL",
    };
    (
        format!("location_id=$1 AND target=$2 AND state_schema=$3 AND {database}"),
        parameters,
    )
}

/// One stored token row, or `None` for a kind this server doesn't know.
pub(crate) fn scan_token(row: &Row) -> Option<WarehouseScanToken> {
    let kind = row["kind"].as_str().and_then(known_kind)?;
    Some(WarehouseScanToken {
        location: WarehouseStateLocation {
            database: row["state_database"]
                .as_str()
                .filter(|database| !database.is_empty())
                .map(str::to_owned),
            schema: row["state_schema"].as_str()?.to_owned(),
        },
        kind,
        recorded: WarehouseScanTokenState {
            token: row["token"].as_str()?.to_owned(),
            reconciled: flag(&row["reconciled"]),
            delivered: flag(&row["delivered"]),
            mirrored: row["mirrored"].as_u64(),
        },
    })
}

/// The history kind named `name`.
fn known_kind(name: &str) -> Option<WarehouseHistoryKind> {
    WarehouseHistoryKind::ALL
        .into_iter()
        .find(|kind| kind.as_str() == name)
}

/// A stored flag, a boolean on PostgreSQL and an integer on SQLite.
fn flag(value: &serde_json::Value) -> bool {
    value.as_bool().unwrap_or_else(|| value.as_i64() == Some(1))
}

/// One branch of a namespace's probe: each text column with the value it equals, or none to match NULL.
type ProbeBranch = Vec<(&'static str, Option<String>)>;

/// In one writer turn, read the page of `table`'s rows after `after` in event ID order and delete those that aren't among the newest `versions` of their namespace; the rows deleted, and where the next page starts, none once this page was the last. A row stored behind the cursor waits for the next pass; one stored ahead of it is weighed with the rest of its namespace when its page comes.
pub(crate) async fn prune_history_page(
    store: &ControlStore,
    (table, versions): (StateHistoryTable, i64),
    after: Option<Uuid>,
) -> Result<(usize, Option<Uuid>), ControlError> {
    write(store, |transaction| async move {
        let (columns, name, lead) = match table {
            StateHistoryTable::Fingerprints => (
                FINGERPRINT_NAMESPACE.join(","),
                "sqb_warehouse_fingerprints",
                "node_type,node_name,target_database,target_schema,target_name",
            ),
            StateHistoryTable::AuditResults => (
                format!("{},binding_key,audit_name", AUDIT_NAMESPACE.join(",")),
                "sqb_warehouse_audit_results",
                "binding_key",
            ),
        };
        let cursor = if after.is_some() { "WHERE event_id>$1 " } else { "" };
        let (mut transaction, page) = query(
            transaction,
            &format!(
                "SELECT event_id,location_id,{columns} FROM {name} {cursor}ORDER BY event_id LIMIT {STATE_HISTORY_PRUNE_BATCH}"
            ),
            after.map(Parameter::Id).into_iter().collect(),
        )
        .await?;
        let ids: Vec<Uuid> = page
            .iter()
            .map(|row| row_uuid(row, "event_id"))
            .collect::<Result<_, _>>()?;
        let next = ids
            .last()
            .copied()
            .filter(|_| ids.len() == STATE_HISTORY_PRUNE_BATCH);
        let namespaces: BTreeSet<(Uuid, Vec<ProbeBranch>)> = page
            .iter()
            .map(|row| Ok((row_uuid(row, "location_id")?, history_namespace(table, row))))
            .collect::<Result<_, ControlError>>()?;
        let namespaces: Vec<(Uuid, Vec<ProbeBranch>)> = namespaces.into_iter().collect();
        let mut kept: BTreeSet<Uuid> = BTreeSet::new();
        for chunk in namespaces.chunks(NAMESPACE_PROBES_PER_STATEMENT) {
            let (sql, parameters) = kept_probe((name, lead), chunk, versions);
            let rows;
            (transaction, rows) = query(transaction, &sql, parameters).await?;
            for row in &rows {
                kept.insert(row_uuid(row, "event_id")?);
            }
        }
        let pruned: Vec<Parameter> = ids
            .into_iter()
            .filter(|id| !kept.contains(id))
            .map(Parameter::Id)
            .collect();
        if pruned.is_empty() {
            return Ok((transaction, (0, next)));
        }
        let returning = match table {
            StateHistoryTable::Fingerprints => "definition_text_hash",
            StateHistoryTable::AuditResults => "event_id",
        };
        let deleted;
        (transaction, deleted) = query(
            transaction,
            &format!(
                "DELETE FROM {name} WHERE event_id IN ({}) RETURNING {returning}",
                Parameter::placeholders(1..=pruned.len())
            ),
            pruned,
        )
        .await?;
        if table == StateHistoryTable::Fingerprints {
            transaction = drop_unused_texts(transaction, &deleted).await?;
        }
        Ok((transaction, (deleted.len(), next)))
    })
    .await
}

/// The probe branches naming `row`'s namespace in `table` within its location. A check result's namespace holds results bound to its check and unbound results named after it.
fn history_namespace(table: StateHistoryTable, row: &Row) -> Vec<ProbeBranch> {
    let value = |column: &str| row.get(column).and_then(Value::as_str).map(str::to_owned);
    match table {
        StateHistoryTable::Fingerprints => vec![
            FINGERPRINT_NAMESPACE
                .iter()
                .map(|column| (*column, value(column)))
                .collect(),
        ],
        StateHistoryTable::AuditResults => {
            let scope: ProbeBranch = AUDIT_NAMESPACE
                .iter()
                .map(|column| (*column, value(column)))
                .collect();
            let check = value("binding_key").or_else(|| value("audit_name"));
            let mut bound = scope.clone();
            bound.push(("binding_key", check.clone()));
            let mut unbound = scope;
            unbound.extend([("binding_key", None), ("audit_name", check)]);
            vec![bound, unbound]
        }
    }
}

/// One statement listing the newest `versions` rows of each of `namespaces`, each a location and its branches, in table `name`, each branch read newest first from the index that leads with the columns `lead`. `IS NULL` matches a NULL namespace column so both backends can use an index, and ordering by `lead` first, which the namespace fixes anyway, keeps PostgreSQL on that index when a NULL leaves its own order unproven.
fn kept_probe(
    (name, lead): (&str, &str),
    namespaces: &[(Uuid, Vec<ProbeBranch>)],
    versions: i64,
) -> (String, Vec<Parameter>) {
    let mut parameters: Vec<Parameter> = vec![Parameter::Integer(versions)];
    let mut probes: Vec<String> = Vec::with_capacity(namespaces.len());
    for (index, (location, branches)) in namespaces.iter().enumerate() {
        let mut selects: Vec<String> = Vec::with_capacity(branches.len());
        for (part, branch) in branches.iter().enumerate() {
            parameters.push(Parameter::Id(*location));
            let mut conditions: Vec<String> = vec![format!("location_id=${}", parameters.len())];
            for (column, value) in branch {
                let Some(value) = value else {
                    conditions.push(format!("{column} IS NULL"));
                    continue;
                };
                parameters.push(Parameter::Text(value.clone()));
                conditions.push(format!("{column}=${}", parameters.len()));
            }
            selects.push(format!(
                "SELECT event_id, observed_at FROM (SELECT event_id, observed_at FROM {name} WHERE {} \
                 ORDER BY {lead},observed_at DESC,event_id DESC LIMIT $1) b{part}",
                conditions.join(" AND ")
            ));
        }
        probes.push(format!(
            "SELECT event_id FROM (SELECT event_id FROM ({}) n ORDER BY observed_at DESC, event_id DESC LIMIT $1) k{index}",
            selects.join(" UNION ALL ")
        ));
    }
    (probes.join(" UNION ALL "), parameters)
}

/// Delete the source texts of the `deleted` builds that no build or snapshot still uses.
async fn drop_unused_texts(
    transaction: ControlTransaction,
    deleted: &[Row],
) -> Result<ControlTransaction, ControlError> {
    let texts: Vec<Parameter> = deleted
        .iter()
        .filter_map(|row| row["definition_text_hash"].as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|hash| Parameter::Text(hash.to_owned()))
        .collect();
    if texts.is_empty() {
        return Ok(transaction);
    }
    let (transaction, _) = query(
        transaction,
        &format!(
            "DELETE FROM sqb_source_texts WHERE text_hash IN ({}) \
             AND NOT EXISTS (SELECT 1 FROM sqb_warehouse_fingerprints f WHERE f.definition_text_hash=sqb_source_texts.text_hash) \
             AND NOT EXISTS (SELECT 1 FROM sqb_snapshot_sources s WHERE s.text_hash=sqb_source_texts.text_hash)",
            Parameter::placeholders(1..=texts.len())
        ),
        texts,
    )
    .await?;
    Ok(transaction)
}

/// The ID in `column` of a mirrored row.
fn row_uuid(row: &Row, column: &str) -> Result<Uuid, ControlError> {
    serde_json::from_value(row[column].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))
}
