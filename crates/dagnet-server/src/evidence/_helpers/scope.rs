use crate::evidence::main::run_invocations::run_invocations;
use crate::evidence::models::RunRecallScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::Value;
use uuid::Uuid;
/// `None` when the run is not in this location and target.
pub(crate) async fn run_recall_scope(
    transaction: ControlTransaction,
    (location_id, target, run_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<RunRecallScope>), ControlError> {
    let (transaction, runs) = query(
        transaction,
        "SELECT selection_json FROM {prefix}runs WHERE run_id=$1 AND location_id=$2 AND target=$3",
        vec![
            Parameter::Id(run_id),
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    let Some(run) = runs.first() else {
        return Ok((transaction, None));
    };
    let selection = match &run["selection_json"] {
        Value::String(text) => serde_json::from_str(text),
        other => serde_json::from_value(other.clone()),
    }
    .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, namespaces) = run_invocations(transaction, run_id).await?;
    Ok((
        transaction,
        Some(RunRecallScope {
            namespaces,
            selection,
        }),
    ))
}
