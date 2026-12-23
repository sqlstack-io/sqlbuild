//! `recorded_skip`: the skipped version a member's version-skipped event `payload` records, with the member that skipped it.

use crate::run_core::runs::models::SkippedVersion;
use dagnet_store::store::errors::ControlError;

/// The skipped version a member's version-skipped event `payload` records, with the member that skipped it.
pub(crate) fn recorded_skip(payload: &serde_json::Value) -> Result<SkippedVersion, ControlError> {
    let mut skip: SkippedVersion = serde_json::from_value(payload["version"]["skipped"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    payload["version"]["job_key"]
        .as_str()
        .unwrap_or_default()
        .clone_into(&mut skip.job_key);
    Ok(skip)
}
