//! A plan's result that the server writes in place of the location's answer.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::platform::models::{LocationWorkOutcome, LocationWorkResult};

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
