//! A plan's result that the server writes in place of the location's answer.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::platform::models::{LocationWorkOutcome, LocationWorkResult};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The plan answered with `error`, a `{"code", "message"}` object, under no claim, so the location's own late answer is refused.
pub(crate) fn plan_error_result(session_id: Uuid, error: Value) -> LocationWorkResult {
    LocationWorkResult {
        claim_id: Uuid::nil(),
        session_id,
        outcome: LocationWorkOutcome::Plan {
            document: json!({ "error": error }),
            diffs: Default::default(),
        },
    }
}

/// Finish each unfinished plan, by request and session, with `error`, so a location that has not taken it never does and a late result or progress report from one that has is refused.
pub(crate) async fn finish_plans_with_error(
    transaction: ControlTransaction,
    plans: &[(Uuid, Option<Uuid>)],
    error: &Value,
) -> Result<ControlTransaction, ControlError> {
    let results: Vec<(Uuid, LocationWorkResult)> = plans
        .iter()
        .map(|(request_id, session_id)| {
            (
                *request_id,
                plan_error_result(session_id.unwrap_or_else(Uuid::nil), error.clone()),
            )
        })
        .collect();
    finish_work_with_errors(transaction, results).await
}

/// Write the individual failures together so a full cleanup page fits in one writer turn.
pub(crate) async fn finish_work_with_errors(
    mut transaction: ControlTransaction,
    results: Vec<(Uuid, LocationWorkResult)>,
) -> Result<ControlTransaction, ControlError> {
    if results.is_empty() {
        return Ok(transaction);
    }
    let now = transaction.now;
    let source = transaction.json_rows("$2", &[("request_id", "uuid"), ("result_json", "jsonb")]);
    let rows: Vec<Value> = results
        .into_iter()
        .map(|(request_id, result)| {
            json!({
                "request_id": request_id,
                "result_json": transaction.json_cell(Parameter::Json(json!(result))),
            })
        })
        .collect();
    for chunk in ControlTransaction::json_chunks(rows) {
        (transaction, _) = query(
            transaction,
            &format!(
                "UPDATE sqb_location_work AS w SET result_json=j.result_json, completed_at=$1 \
                      FROM {source} WHERE w.request_id=j.request_id AND w.completed_at IS NULL"
            ),
            vec![Parameter::Time(now), Parameter::Json(Value::Array(chunk))],
        )
        .await?;
    }
    Ok(transaction)
}
