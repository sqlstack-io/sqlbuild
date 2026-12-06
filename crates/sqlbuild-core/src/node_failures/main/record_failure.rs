//! The one place a node's failure is recorded, refusing a failure that says nothing.

use crate::node_failures::errors::FailureRecordError;
use crate::node_failures::models::{FailureParts, FailureRecord, RaisedException};

/// The record of `parts`: the site's reason, the exception's text, or both joined; refused when neither says anything.
pub fn record_failure(parts: FailureParts) -> Result<FailureRecord, FailureRecordError> {
    let stated: Option<&str> = parts
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    let raised: Option<String> = parts.error.as_ref().map(raised_text);
    let reason: String = match (stated, raised) {
        (Some(stated), Some(raised)) => format!("{stated}: {raised}"),
        (Some(stated), None) => stated.to_owned(),
        (None, Some(raised)) => raised,
        (None, None) => {
            return Err(FailureRecordError {
                node: parts.node,
                code_path: parts.code_path,
            });
        }
    };
    Ok(FailureRecord {
        node: parts.node,
        reason,
        phase: parts.phase,
        code: parts.code,
        error_type: parts.error.map(|error| error.type_name),
        detail: parts.detail.filter(|detail| !detail.trim().is_empty()),
        code_path: parts.code_path,
    })
}

/// An exception's message, or its class and place when it has none.
fn raised_text(error: &RaisedException) -> String {
    let message: &str = error.message.trim();
    if !message.is_empty() {
        return message.to_owned();
    }
    match &error.place {
        Some(place) => format!("{} raised without a message ({place})", error.type_name),
        None => format!("{} raised without a message", error.type_name),
    }
}
