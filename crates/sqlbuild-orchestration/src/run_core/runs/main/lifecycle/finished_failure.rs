//! `finished_failure`: the error text and failure phase of a stored node-finished fact; both `None` when there is no fact.

use crate::run_core::runs::types::RunChangeKind;
use dagnet_store::store::errors::ControlError;
use serde_json::Value;

/// The error text and failure phase of a stored node-finished fact; both `None` when there is no fact.
pub(crate) fn finished_failure<C: RunChangeKind>(
    payload: &Value,
) -> Result<(Option<String>, Option<String>), ControlError> {
    Ok(C::stored(payload)?.map_or((None, None), C::node_failure))
}
