//! Source conditions read the latest warehouse observation of each selected source, a page at a time.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use dagnet_core::digest::main::sha256_hex::sha256_hex;

use crate::sensors::constants::{SOURCE_BASELINE_BATCH_SIZE, TIMESTAMP_VALUE_KIND};
use crate::sensors::models::{SensorCondition, SensorEvent};
use crate::sensors::types::NextEvent;
use crate::sensors::types::SourcePage;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::warehouse_metadata::models::WarehouseFreshnessRecord;
use dagnet_server::sensors::constants::RECENT_EVENT_PAGES;
use dagnet_server::sensors::models::{EventScope, SensorCursor};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

/// The oldest source event on the cursor's page the sensor has not handled, or the next page to read.
pub(crate) async fn next_source_event(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, cursor): (&SensorCondition, &SensorCursor),
) -> Result<(ControlTransaction, NextEvent), ControlError> {
    let (mut transaction, (events, next)) =
        page_events(transaction, scope, (condition, cursor.custom.as_deref())).await?;
    for event in events {
        let delivered;
        (transaction, delivered) = was_delivered(transaction, scope, event.id()).await?;
        if !delivered {
            return Ok((
                transaction,
                NextEvent::Found {
                    event: Box::new(event),
                    cursor_after: cursor.clone(),
                },
            ));
        }
    }
    let more = next.is_some();
    Ok((
        transaction,
        NextEvent::Nothing {
            cursor: SensorCursor {
                custom: next,
                ..cursor.clone()
            },
            more,
        },
    ))
}

/// How many of the selected sources' current events the sensor hasn't handled, counted up to `limit`, and whether more follow.
pub(crate) async fn pending_source_events(
    mut transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, limit): (&SensorCondition, usize),
) -> Result<(ControlTransaction, (usize, bool)), ControlError> {
    let mut counted: usize = 0;
    let mut start: Option<String> = None;
    loop {
        let (page, next);
        (transaction, (page, next)) =
            page_events(transaction, scope, (condition, start.as_deref())).await?;
        for event in page {
            let delivered;
            (transaction, delivered) = was_delivered(transaction, scope, event.id()).await?;
            counted += usize::from(!delivered);
            if counted > limit {
                return Ok((transaction, (limit, true)));
            }
        }
        if next.is_none() {
            return Ok((transaction, (counted, false)));
        }
        start = next;
    }
}

/// Record every selected source's current event as handled, so a sensor starting now is never called with one from before.
pub(crate) async fn deliver_current_source_events(
    mut transaction: ControlTransaction,
    scope: EventScope<'_>,
    conditions: &[(Uuid, &SensorCondition)],
) -> Result<ControlTransaction, ControlError> {
    let mut deliveries: Vec<Value> = Vec::new();
    for stale in [false, true] {
        let mut watchers: BTreeMap<&str, Vec<(Uuid, Option<NonZeroU32>)>> = BTreeMap::new();
        for (id, condition) in conditions {
            let (keys, after) = match condition {
                SensorCondition::SourceNewData { selection } if !stale => (selection, None),
                SensorCondition::SourceStale {
                    selection,
                    after_seconds,
                } if stale => (selection, Some(*after_seconds)),
                _ => continue,
            };
            for key in keys {
                watchers.entry(key).or_default().push((*id, after));
            }
        }
        let keys: Vec<_> = watchers.keys().copied().collect();
        for batch in keys.chunks(SOURCE_BASELINE_BATCH_SIZE) {
            let selection: BTreeSet<String> = batch.iter().map(|key| (*key).to_owned()).collect();
            let nodes;
            (transaction, nodes) =
                read_snapshot_nodes(transaction, scope.snapshot_id, &selection).await?;
            let definitions: Vec<_> = nodes
                .into_iter()
                .map(|(key, node)| (key, node.definition))
                .collect();
            let rows;
            (transaction, rows) =
                read_observations(transaction, scope, (definitions, stale)).await?;
            for row in rows {
                let key = row["node_key"].as_str().unwrap_or_default();
                let record = freshness_record(&row)?;
                for (id, after) in &watchers[key] {
                    let event_id = match after {
                        Some(delay) if stale_version(&record, transaction.now, *delay)? => {
                            version_id(("stale", key), &record, *delay)?
                        }
                        Some(_) => continue,
                        None => version_id(("source", key), &record, &row["streak_start"])?,
                    };
                    deliveries.push(json!({"trigger_id":id,"event_id":event_id}));
                }
            }
        }
    }
    let source = transaction.json_rows("$1", &[("trigger_id", "uuid"), ("event_id", "text")]);
    for chunk in ControlTransaction::json_chunks(deliveries) {
        (transaction, _) = query(transaction, &format!("INSERT INTO sqb_sensor_deliveries (trigger_id,event_id) SELECT j.trigger_id,j.event_id FROM {source} WHERE true ON CONFLICT (trigger_id,event_id) DO NOTHING"), vec![Parameter::Json(Value::Array(chunk))]).await?;
    }
    Ok(transaction)
}

/// Up to `limit` of the selected sources' current events, newest first, whether or not the sensor handled them.
pub(crate) async fn recent_source_events(
    mut transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, limit): (&SensorCondition, usize),
) -> Result<(ControlTransaction, Vec<SensorEvent>), ControlError> {
    let mut events: Vec<SensorEvent> = Vec::new();
    let mut start: Option<String> = None;
    for _ in 0..RECENT_EVENT_PAGES {
        let (page, next);
        (transaction, (page, next)) =
            page_events(transaction, scope, (condition, start.as_deref())).await?;
        events.extend(page);
        if next.is_none() {
            break;
        }
        start = next;
    }
    events.sort_by_key(|event| std::cmp::Reverse(event.occurred_at()));
    events.truncate(limit);
    Ok((transaction, events))
}

/// The current event of each source on the page after `start`, and where the next page starts.
async fn page_events(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (condition, start): (&SensorCondition, Option<&str>),
) -> Result<(ControlTransaction, (Vec<SensorEvent>, Option<String>)), ControlError> {
    let (selection, stale_after) = match condition {
        SensorCondition::SourceNewData { selection } => (selection, None),
        SensorCondition::SourceStale {
            selection,
            after_seconds,
        } => (selection, Some(*after_seconds)),
        _ => {
            return Err(ControlError::Invalid(
                "a source condition is required".into(),
            ));
        }
    };
    let (transaction, (nodes, next)) = source_page(transaction, (scope, start), selection).await?;
    let (transaction, rows) =
        read_observations(transaction, scope, (nodes, stale_after.is_some())).await?;
    let mut events: Vec<SensorEvent> = Vec::new();
    for row in rows {
        let key = row["node_key"].as_str().unwrap_or_default();
        let record = freshness_record(&row)?;
        let event = match stale_after {
            None => SensorEvent::SourceNewData {
                id: version_id(("source", key), &record, &row["streak_start"])?,
                occurred_at: record.observed_at,
                source: key.into(),
                data_version: record.data_version,
                target: scope.target.into(),
            },
            Some(after_seconds) => {
                if !stale_version(&record, transaction.now, after_seconds)? {
                    continue;
                }
                SensorEvent::SourceStale {
                    id: version_id(("stale", key), &record, after_seconds)?,
                    occurred_at: record.observed_at,
                    source: key.into(),
                    data_version: record.data_version,
                    after_seconds: after_seconds.get(),
                    target: scope.target.into(),
                }
            }
        };
        events.push(event);
    }
    Ok((transaction, (events, next)))
}

async fn read_observations(
    mut transaction: ControlTransaction,
    scope: EventScope<'_>,
    (nodes, stale): (Vec<(String, Value)>, bool),
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let selected: Vec<Value> = nodes.into_iter().map(|(key, definition)| json!({
        "node_key":key, "source_name":key.replacen("source:", "", 1),
        "db_name":definition["namespace"].get(0).unwrap_or(&definition["database"]).as_str(),
        "schema_name":definition["namespace"].get(1).unwrap_or(&definition["schema"]).as_str(),
        "table_name":definition["table"].as_str()
    })).collect();
    let sql = observations(&transaction, stale);
    let mut rows: Vec<Row> = Vec::new();
    for chunk in ControlTransaction::json_chunks(selected) {
        let found;
        (transaction, found) = query(
            transaction,
            &sql,
            vec![
                Parameter::Id(scope.location_id),
                Parameter::Text(scope.target.to_owned()),
                Parameter::Json(Value::Array(chunk)),
            ],
        )
        .await?;
        rows.extend(found);
    }
    Ok((transaction, rows))
}

/// Select one observation per physical relation. A returning version starts a new streak after the last different version.
fn observations(transaction: &ControlTransaction, stale: bool) -> String {
    let selected = transaction.json_rows(
        "$3",
        &[
            ("node_key", "text"),
            ("source_name", "text"),
            ("db_name", "text"),
            ("schema_name", "text"),
            ("table_name", "text"),
        ],
    );
    let order = transaction.byte_order("j.node_key");
    let scope = |alias: &str| {
        format!(
            "{alias}.location_id=$1 AND {alias}.target=$2 AND {alias}.record_json->>'source_name'=j.source_name \
      AND ({alias}.record_json->>'target_database') IS NOT DISTINCT FROM j.db_name \
      AND ({alias}.record_json->>'target_schema') IS NOT DISTINCT FROM j.schema_name \
      AND ({alias}.record_json->>'target_name') IS NOT DISTINCT FROM j.table_name"
        )
    };
    let latest = scope("f");
    if stale {
        return format!(
            "SELECT j.node_key, latest.record_json FROM {selected} JOIN sqb_warehouse_freshness latest \
            ON latest.event_id=(SELECT f.event_id FROM sqb_warehouse_freshness f WHERE {latest} ORDER BY f.observed_at DESC,f.event_id DESC LIMIT 1) ORDER BY {order}"
        );
    }
    let streak = scope("s");
    let other = scope("o");
    format!(
        "SELECT j.node_key, latest.record_json, (SELECT s.event_id FROM sqb_warehouse_freshness s WHERE {streak} \
        AND s.record_json->>'data_version' IS NOT NULL AND s.record_json->>'data_version_hash'=latest.record_json->>'data_version_hash' \
        AND NOT EXISTS (SELECT 1 FROM sqb_warehouse_freshness o WHERE {other} AND o.record_json->>'data_version' IS NOT NULL \
        AND o.record_json->>'data_version_hash'<>latest.record_json->>'data_version_hash' \
        AND (o.received_at,o.observed_at,o.event_id)>(s.received_at,s.observed_at,s.event_id)) \
        ORDER BY s.received_at,s.observed_at,s.event_id LIMIT 1) AS streak_start \
        FROM {selected} JOIN sqb_warehouse_freshness latest ON latest.event_id=(SELECT f.event_id FROM sqb_warehouse_freshness f \
        WHERE {latest} AND f.record_json->>'data_version' IS NOT NULL ORDER BY f.received_at DESC,f.observed_at DESC,f.event_id DESC LIMIT 1) ORDER BY {order}"
    )
}

/// The freshness record a row holds.
fn freshness_record(
    row: &BTreeMap<String, serde_json::Value>,
) -> Result<WarehouseFreshnessRecord, ControlError> {
    serde_json::from_value(row["record_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))
}

/// A source event's stable ID: `kind`, then a digest of the source, its relation, its version and `also`.
fn version_id(
    (kind, key): (&str, &str),
    record: &WarehouseFreshnessRecord,
    also: impl serde::Serialize,
) -> Result<String, ControlError> {
    let identity = serde_json::to_vec(&(
        key,
        &record.target_database,
        &record.target_schema,
        &record.target_name,
        &record.data_version_hash,
        also,
    ))
    .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok(format!("{kind}:{}", sha256_hex(&identity)))
}

/// Whether the sensor already handled the source event `id`; source events have no storage order to pass.
async fn was_delivered(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    id: &str,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT 1 AS delivered FROM sqb_sensor_deliveries WHERE trigger_id=$1 AND event_id=$2",
        vec![Parameter::Id(scope.trigger_id), Parameter::Text(id.into())],
    )
    .await?;
    Ok((transaction, !rows.is_empty()))
}

/// One page of selected source definitions after the cursor's last key, and the next page's start.
async fn source_page(
    transaction: ControlTransaction,
    (scope, start): (EventScope<'_>, Option<&str>),
    selection: &BTreeSet<String>,
) -> Result<SourcePage, ControlError> {
    let mut remaining = selection
        .iter()
        .filter(|key| start.is_none_or(|after| key.as_str() > after));
    let page: BTreeSet<String> = remaining.by_ref().take(100).cloned().collect();
    let next = remaining
        .next()
        .is_some()
        .then(|| page.last().cloned())
        .flatten();
    let (transaction, nodes) = read_snapshot_nodes(transaction, scope.snapshot_id, &page).await?;
    Ok((
        transaction,
        (
            nodes
                .into_iter()
                .map(|(key, node)| (key, node.definition))
                .collect(),
            next,
        ),
    ))
}

fn stale_version(
    record: &WarehouseFreshnessRecord,
    now: DateTime<Utc>,
    after_seconds: NonZeroU32,
) -> Result<bool, ControlError> {
    let Some(version) = record
        .data_version
        .as_deref()
        .filter(|_| record.value_kind == TIMESTAMP_VALUE_KIND)
    else {
        return Ok(false);
    };
    let instant = DateTime::parse_from_rfc3339(version)
        .map(|value| value.with_timezone(&Utc))
        .or_else(|_| {
            NaiveDateTime::parse_from_str(version, "%Y-%m-%dT%H:%M:%S%.f")
                .map(|value| value.and_utc())
        })
        .map_err(|_| {
            ControlError::Invalid(
                "timestamp source freshness version is not an ISO datetime".into(),
            )
        })?;
    Ok(now.signed_duration_since(instant) > TimeDelta::seconds(i64::from(after_seconds.get())))
}
