//! Whether a finished worker container may go: only once its run's ending is recorded and its claim released.

use chrono::{DateTime, Utc};
use dagnet_server::runs::main::claims::claim_id::claim_id;
use dagnet_server::sandbox_workers::models::Removal;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::read_records::read_records;
use dagnet_store::store::models::{ControlStore, Parameter};
use uuid::Uuid;

/// The container of `run_id` at `location_id`'s `target`, labelled with `claim`. It stays while the run is not ended, still holds its claim, or the label names another claim. A successful run's container goes at once; any other ending's goes once it is older than the retention, measured on the database clock.
pub async fn container_removal(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    (run_id, claim): (Uuid, Uuid),
) -> Result<Removal, ControlError> {
    if claim != claim_id(run_id) {
        return Ok(Removal::Keep);
    }
    let now: &str = match store {
        ControlStore::Postgres(_) => "clock_timestamp()",
        ControlStore::Sqlite(_) => "strftime('%Y-%m-%dT%H:%M:%f000Z','now')",
    };
    let rows: Vec<serde_json::Value> = read_records(
        store,
        &format!(
            "SELECT status, ended_at, {now} AS now FROM sqb_runs \
             WHERE run_id=$1 AND location_id=$2 AND target=$3 \
             AND ended_at IS NOT NULL AND worker_instance IS NULL"
        ),
        vec![
            Parameter::Id(run_id),
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok(Removal::Keep);
    };
    let time = |column: &str| -> Result<DateTime<Utc>, ControlError> {
        serde_json::from_value(row[column].clone())
            .map_err(|_| ControlError::Schema(format!("run {run_id} has an unreadable {column}")))
    };
    Ok(match row["status"].as_str() {
        Some("success" | "warn" | "skipped") => Removal::Remove,
        Some("failed" | "cancelled" | "blocked") => {
            let age = (time("now")? - time("ended_at")?).num_seconds();
            Removal::RemoveAfter(u64::try_from(age).unwrap_or(0))
        }
        _ => Removal::Keep,
    })
}
