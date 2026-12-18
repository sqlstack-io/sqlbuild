//! Heartbeats refresh one instance and notify its observers. Polls and the watchdog own stalled work.

use serde_json::json;
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;
use uuid::Uuid;

use crate::platform::models::LocationHealthReport;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{
    Change, ChangeMessage, ChangeTopic, ControlStore, Parameter, TransactionMode,
};

pub(crate) async fn location_heartbeat(
    store: &ControlStore,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<bool, ControlError> {
    let mode = match store {
        ControlStore::Postgres(pool) => {
            if refresh(pool, location_id, report).await? {
                return Ok(true);
            }
            TransactionMode::Read
        }
        ControlStore::Sqlite(_) => TransactionMode::Write,
    };
    let transaction = begin(store, mode).await?;
    let (transaction, rows) = query(transaction,
        "SELECT instance.location_id AS instance_location, instance.health_json AS report \
         FROM sqb_locations location LEFT JOIN sqb_location_instances instance ON instance.instance_id=$1 \
         WHERE location.location_id=$2 AND location.archived_at IS NULL",
        vec![Parameter::Id(report.session_id), Parameter::Id(location_id)]).await?;
    let row = rows
        .first()
        .ok_or_else(|| ControlError::Invalid("active location is required".into()))?;
    if let Some(previous) = row.get("report").filter(|value| !value.is_null()) {
        let previous: LocationHealthReport = serde_json::from_value(previous.clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        if row.get("instance_location") != Some(&json!(location_id))
            || previous.target != report.target
        {
            return Err(ControlError::Invalid(
                "location instance belongs to another scope".into(),
            ));
        }
        if previous == *report {
            commit(transaction).await?;
            return Ok(false);
        }
        if previous.event_id == report.event_id {
            return Err(ControlError::Invalid(
                "location health event ID already has different content".into(),
            ));
        }
    }
    if mode == TransactionMode::Read {
        commit(transaction).await?;
        return Ok(false);
    }
    let now = transaction.now;
    let (mut transaction, _) = query(transaction,
        "INSERT INTO sqb_location_instances (instance_id, location_id, target, last_seen_at, health_json) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (instance_id) DO UPDATE SET last_seen_at=$4, health_json=$5",
        vec![Parameter::Id(report.session_id), Parameter::Id(location_id), Parameter::Text(report.target.clone()),
             Parameter::Time(now), Parameter::Json(json!(report))]).await?;
    transaction
        .changes
        .insert(Change::LocationHealth(location_id, report.target.clone()));
    commit(transaction).await?;
    Ok(true)
}

async fn refresh(
    pool: &sqlx_postgres::PgPool,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<bool, ControlError> {
    #[cfg(test)]
    let now = crate::store::tests::clock_helpers::database_clock();
    #[cfg(not(test))]
    let now: Option<chrono::DateTime<chrono::Utc>> = None;
    let message = ChangeMessage::Changed {
        location_id,
        target_hash: sha256_hex(report.target.as_bytes()),
        topic: ChangeTopic::LocationHealth,
    };
    let (notified,): (i64,) = sqlx_core::query_as::query_as(
        "WITH active AS (SELECT location_id FROM sqb_locations WHERE location_id=$2 AND archived_at IS NULL FOR SHARE), \
         refreshed AS (INSERT INTO sqb_location_instances AS i (instance_id, location_id, target, last_seen_at, health_json) \
         SELECT $1, location_id, $3, COALESCE($4, statement_timestamp()), $5 FROM active \
         ON CONFLICT (instance_id) DO UPDATE SET last_seen_at=GREATEST(i.last_seen_at, excluded.last_seen_at), health_json=excluded.health_json \
         WHERE i.location_id=excluded.location_id AND i.target=excluded.target \
         AND i.health_json->>'event_id' <> excluded.health_json->>'event_id' RETURNING instance_id) \
         SELECT COUNT(pg_notify('sqb_changes_' || md5(current_schema()), $6)) FROM refreshed",
    ).bind(report.session_id).bind(location_id).bind(&report.target).bind(now).bind(json!(report)).bind(json!(message).to_string()).fetch_one(pool).await?;
    Ok(notified != 0)
}
