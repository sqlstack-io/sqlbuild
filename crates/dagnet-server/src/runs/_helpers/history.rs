use crate::runs::models::UnreadableRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;
use serde_json::Value;
/// The runs `filter` keeps, after the location and target in `$1` and `$2` and at most `$3` of them, each decoded on its own: the rows that decode, and a marker for each that doesn't, in the order the filter sets.
pub(crate) async fn runs_where<R: serde::de::DeserializeOwned>(
    fields: &'static str,
    transaction: ControlTransaction,
    filter: &str,
    parameters: Vec<Parameter>,
) -> Result<(ControlTransaction, (Vec<R>, Vec<UnreadableRun>)), ControlError> {
    let (transaction, rows) = query(transaction, &format!(
        "SELECT r.run_id, r.location_id, r.target, r.snapshot_id, s.generation AS snapshot_generation, s.git_revision, \
         s.git_dirty, r.image_id, r.job_key, r.kind, r.origin, r.parent_run_id, r.root_run_id, \
         r.trigger_id, t.name AS trigger_name, r.tick_id, r.rerun_of_run_id, r.requested_by, p.name AS requester_name, r.priority, \
         r.status, r.status_reason, r.queued_at, r.launched_at, r.started_at, r.ended_at, r.cancel_requested_at, \
         r.last_heartbeat_at, r.node_counts_json, r.last_event_storage_id, {fields} \
         FROM {{prefix}}runs r LEFT JOIN {{prefix}}triggers t ON t.trigger_id=r.trigger_id \
         LEFT JOIN {{prefix}}snapshots s ON s.snapshot_id=r.snapshot_id \
         LEFT JOIN {{prefix}}principals p ON 'principal:' || CAST(p.principal_id AS TEXT)=r.requested_by \
         WHERE r.location_id=$1 AND r.target=$2 {filter} LIMIT $3"),
        parameters).await?;
    let mut runs: Vec<R> = Vec::with_capacity(rows.len());
    let mut unreadable: Vec<UnreadableRun> = Vec::new();
    for row in rows {
        let key: Row = [("run_id", &row), ("queued_at", &row)]
            .into_iter()
            .map(|(column, row)| {
                (
                    column.to_owned(),
                    row.get(column).cloned().unwrap_or(Value::Null),
                )
            })
            .collect();
        match decode_row::<R>(row) {
            Ok(run) => runs.push(run),
            Err(error) => {
                let why = decode_failure(error);
                let marker: UnreadableRun = decode_row(
                    key.into_iter()
                        .chain([("error".to_owned(), Value::String(why.clone()))])
                        .collect(),
                )
                .map_err(|_| ControlError::Invalid(why))?;
                unreadable.push(marker);
            }
        }
    }
    Ok((transaction, (runs, unreadable)))
}
/// What a row that doesn't decode says went wrong, for its marker or failure reason.
pub(in crate::runs) fn decode_failure(error: ControlError) -> String {
    match error {
        ControlError::Invalid(message) => message,
        other => other.to_string(),
    }
}
