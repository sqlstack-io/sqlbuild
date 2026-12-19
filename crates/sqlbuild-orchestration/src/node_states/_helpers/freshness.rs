//! Each source's newest freshness observation, judged against its age policy as `sqb freshness` judges it.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDateTime, Timelike, Utc};
use dagnet_cursor::algebra::models::{CivilDate, LocalDateTime};
use serde_json::Value;
use sqlbuild_state::freshness::constants::TIMESTAMP_VALUE_KIND;
use sqlbuild_state::freshness::main::age_status::age_status;
use sqlbuild_state::freshness::main::threshold_seconds::threshold_seconds;
use sqlbuild_state::freshness::models::AgeStatus;
use uuid::Uuid;

use crate::node_states::models::{FreshnessStatus, ObservedSource, SourceFreshness};
use crate::warehouse_metadata::models::WarehouseFreshnessRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;

/// The newest observation of each source name and relation in the target.
const NEWEST_OBSERVATIONS_SQL: &str = "SELECT record_json FROM (SELECT record_json, ROW_NUMBER() OVER \
    (PARTITION BY record_json ->> 'source_name', record_json ->> 'target_database', record_json ->> 'target_schema', \
    record_json ->> 'target_name' ORDER BY observed_at DESC, event_id DESC) AS newest \
    FROM sqb_warehouse_freshness WHERE location_id=$1 AND target=$2) observations WHERE newest=1";
/// How a timestamp data version without an offset is written.
const NAIVE_TIMESTAMP_FORMAT: &str = "%Y-%m-%dT%H:%M:%S%.f";

/// Each source name's newest observation of each relation.
pub(crate) async fn newest_observations(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<
    (
        ControlTransaction,
        HashMap<ObservedSource, WarehouseFreshnessRecord>,
    ),
    ControlError,
> {
    let (transaction, rows) = query(
        transaction,
        NEWEST_OBSERVATIONS_SQL,
        vec![Parameter::Id(location_id), Parameter::Text(target.into())],
    )
    .await?;
    let mut newest: HashMap<ObservedSource, WarehouseFreshnessRecord> =
        HashMap::with_capacity(rows.len());
    for mut row in rows {
        let record: WarehouseFreshnessRecord =
            serde_json::from_value(row.remove("record_json").unwrap_or_default())
                .map_err(|error| ControlError::Invalid(format!("stored freshness: {error}")))?;
        let observed = ObservedSource {
            source_name: record.source_name.clone(),
            database: record.target_database.clone(),
            schema: record.target_schema.clone(),
            table: record.target_name.clone(),
        };
        newest.insert(observed, record);
    }
    Ok((transaction, newest))
}

/// A source node's freshness from the newest observation of its current relation, if one was observed.
pub(crate) fn node_freshness(
    definition: &Value,
    observations: &HashMap<ObservedSource, WarehouseFreshnessRecord>,
) -> Option<SourceFreshness> {
    let record = observations.get(&observed_source(definition)?)?;
    Some(source_freshness(record, &definition["entry"]["freshness"]))
}

/// The source and relation a source node's observations name, as source sensors match them.
pub(crate) fn observed_source(definition: &Value) -> Option<ObservedSource> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let namespace = &definition["namespace"];
    Some(ObservedSource {
        source_name: text(&definition["name"])?,
        database: text(namespace.get(0).unwrap_or(&definition["database"])),
        schema: text(namespace.get(1).unwrap_or(&definition["schema"])),
        table: text(&definition["table"]),
    })
}

/// A source's freshness from its newest observation and its snapshot `entry`'s `freshness`; like `sqb freshness`, only an aware timestamp is judged, and only against a policy.
pub(crate) fn source_freshness(
    record: &WarehouseFreshnessRecord,
    freshness: &Value,
) -> SourceFreshness {
    let policy = &freshness["age_policy"];
    let (warn_after, error_after) = (
        policy["warn_after"].as_str(),
        policy["error_after"].as_str(),
    );
    let loaded = record
        .data_version
        .as_deref()
        .filter(|_| record.value_kind == TIMESTAMP_VALUE_KIND)
        .and_then(loaded_at);
    let status = match loaded {
        Some((at, true)) if !policy.is_null() => judged(age_status(
            (&local(at), &local(record.observed_at)),
            error_after,
            warn_after,
        )),
        _ => None,
    };
    SourceFreshness {
        status,
        loaded_at: loaded.map(|(at, _)| at),
        checked_at: record.observed_at,
        warn_after_seconds: warn_after.and_then(threshold_seconds),
        error_after_seconds: error_after.and_then(threshold_seconds),
    }
}

/// The age status, or none for a policy `age_status` refuses, which a published snapshot never holds.
fn judged<E>(status: Result<AgeStatus, E>) -> Option<FreshnessStatus> {
    match status {
        Ok(AgeStatus::Pass) => Some(FreshnessStatus::Pass),
        Ok(AgeStatus::Warn) => Some(FreshnessStatus::Warn),
        Ok(AgeStatus::Error) => Some(FreshnessStatus::Error),
        Err(_) => None,
    }
}

/// A timestamp data version in UTC, and whether it carried an offset; a naive one is read as UTC, as source sensors read it.
fn loaded_at(version: &str) -> Option<(DateTime<Utc>, bool)> {
    if let Ok(at) = DateTime::parse_from_rfc3339(version) {
        return Some((at.with_timezone(&Utc), true));
    }
    match NaiveDateTime::parse_from_str(version, NAIVE_TIMESTAMP_FORMAT) {
        Ok(at) => Some((at.and_utc(), false)),
        Err(_) => None,
    }
}

fn local(at: DateTime<Utc>) -> LocalDateTime {
    LocalDateTime {
        date: CivilDate {
            year: i64::from(at.year()),
            month: at.month(),
            day: at.day(),
        },
        hour: at.hour(),
        minute: at.minute(),
        second: at.second(),
        microsecond: at.timestamp_subsec_micros(),
    }
}
