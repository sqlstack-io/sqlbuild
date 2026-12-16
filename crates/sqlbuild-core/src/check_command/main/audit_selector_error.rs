//! C682 for an `audit:` selector, which names no Python check.

use crate::check_command::constants::SELECTION_CODE;
use crate::check_command::errors::CheckSelectionError;

/// C682 pointing `selector`, an `audit:` selector, to `sqb audit`.
#[must_use]
pub fn audit_selector_error(selector: &str) -> CheckSelectionError {
    CheckSelectionError {
        code: SELECTION_CODE,
        message: format!(
            "sqb check runs Python checks, and '{selector}' selects an audit; run audits with sqb audit"
        ),
    }
}
