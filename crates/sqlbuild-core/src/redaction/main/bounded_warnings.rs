//! `bounded_warnings`: a node's warnings as they leave the worker and again as the server reads them.

use std::collections::HashSet;

use crate::redaction::constants::MAX_NODE_WARNINGS;
use crate::redaction::main::redact_error_text::redact_error_text;

/// Each warning redacted and bounded like error text and repeats dropped; past 21, the first 20 and one line counting the rest. A second pass changes nothing.
#[must_use]
pub fn bounded_warnings(warnings: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut distinct: Vec<String> = Vec::new();
    for warning in warnings {
        let warning = redact_error_text(warning.as_ref());
        if seen.insert(warning.clone()) {
            distinct.push(warning);
        }
    }
    if distinct.len() > MAX_NODE_WARNINGS + 1 {
        let more = distinct.len() - MAX_NODE_WARNINGS;
        distinct.truncate(MAX_NODE_WARNINGS);
        distinct.push(format!("and {more} more warnings"));
    }
    distinct
}
