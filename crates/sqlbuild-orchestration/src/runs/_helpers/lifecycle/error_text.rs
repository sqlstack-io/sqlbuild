//! Node error text is normalized while a run change is read, so no caller stores or returns it raw.

use crate::run_core::runs::types::RunChangeKind;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use dagnet_core::redaction::main::bounded_warnings::bounded_warnings;
use dagnet_core::redaction::main::redact_error_text::redact_error_text;

use crate::runs::models::RunChange;
use dagnet_store::store::errors::ControlError;

/// The longest failure phase token a worker may report.
const MAX_PHASE_LENGTH: usize = 32;

pub(crate) fn bounded_error_text<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.map(|text| redact_error_text(&text)))
}

/// Text a worker reports, redacted and bounded like a node's error.
pub(crate) fn bounded_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(redact_error_text(&String::deserialize(deserializer)?))
}

/// A node's warnings as a worker reports them, bounded again whoever sends them.
pub(crate) fn node_warnings<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    Ok(bounded_warnings(
        Option::<Vec<String>>::deserialize(deserializer)?.unwrap_or_default(),
    ))
}

/// A failure phase as a worker reports it: kept only as a short lowercase token, so it can't carry text.
pub(crate) fn failure_phase<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.filter(|phase| is_phase_token(phase)))
}

fn is_phase_token(phase: &str) -> bool {
    (1..=MAX_PHASE_LENGTH).contains(&phase.len()) && phase.bytes().all(is_phase_byte)
}

const fn is_phase_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte == b'_'
}

/// The error text and failure phase of a stored node-finished fact; both `None` when there is no fact.
pub(crate) fn finished_failure(
    payload: &Value,
) -> Result<(Option<String>, Option<String>), ControlError> {
    Ok(RunChange::stored(payload)?.map_or((None, None), RunChange::node_failure))
}
