//! Append scoped location observations without turning health into mutable lifecycle state.

use uuid::Uuid;

use crate::platform::_helpers::health::sync_completions::record_sync_completion;
use crate::platform::_helpers::location::health_events::{append_health, health_event};
use crate::platform::_helpers::location::location_heartbeat::location_heartbeat;
use crate::platform::_helpers::location::reported_generation::reported_generation;
use crate::platform::_helpers::location::rule_findings::check_rule_findings;
use crate::platform::_helpers::plans::load_failure::fail_plans_on_failed_load;
use crate::platform::models::{LocationHealth, LocationHealthReport};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub async fn report_location_health(
    store: &ControlStore,
    location_id: Uuid,
    report: &LocationHealthReport,
) -> Result<bool, ControlError> {
    let generation = reported_generation(report)?;
    check_rule_findings(report)?;
    if matches!(report.health, LocationHealth::Heartbeat {}) {
        return location_heartbeat(store, location_id, report).await;
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let event = health_event(location_id, report, transaction.now);
    let (transaction, rows) = query(
        transaction,
        "SELECT (SELECT payload FROM recall_events WHERE event_id=$1 LIMIT 1) AS payload, \
         (SELECT location_id FROM sqb_locations WHERE location_id=$2 AND archived_at IS NULL) AS location_id, \
         (SELECT snapshot_id FROM sqb_snapshots WHERE location_id=$2 AND target=$3 AND generation=$4) AS snapshot_id",
        vec![Parameter::Text(event.event_id.to_string()), Parameter::Id(location_id),
             Parameter::Text(report.target.clone()), Parameter::Integer(generation.unwrap_or_default())],
    )
    .await?;
    let state = rows
        .first()
        .ok_or_else(|| ControlError::Invalid("location health state is missing".into()))?;
    if !state["payload"].is_null() {
        if state["payload"] != event.payload {
            return Err(ControlError::Invalid(
                "location health event ID already has different content".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    if state["location_id"].is_null() {
        return Err(ControlError::Invalid("active location is required".into()));
    }
    if state["snapshot_id"].is_null() {
        let missing = match report.health {
            LocationHealth::Connection { .. } => {
                Some("connection health requires a published generation")
            }
            LocationHealth::WarehouseSync { .. } => {
                Some("warehouse sync health requires a published generation")
            }
            _ => None,
        };
        if let Some(message) = missing {
            return Err(ControlError::Invalid(message.into()));
        }
    }
    let transaction = append_health(transaction, location_id, (report, event)).await?;
    let transaction = record_sync_completion(transaction, location_id, report).await?;
    let transaction = fail_plans_on_failed_load(transaction, location_id, report).await?;
    commit(transaction).await?;
    Ok(true)
}
