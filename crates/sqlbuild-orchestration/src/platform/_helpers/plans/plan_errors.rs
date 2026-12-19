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
    let now = transaction.now;
    let mut transaction = transaction;
    for (request_id, session_id) in plans {
        let result = plan_error_result(session_id.unwrap_or_else(Uuid::nil), error.clone());
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_location_work SET result_json=$2, completed_at=$3 \
             WHERE request_id=$1 AND completed_at IS NULL",
            vec![
                Parameter::Id(*request_id),
                Parameter::Json(json!(result)),
                Parameter::Time(now),
            ],
        )
        .await?;
    }
    Ok(transaction)
}
