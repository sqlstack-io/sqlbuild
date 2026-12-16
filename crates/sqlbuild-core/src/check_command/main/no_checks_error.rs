//! C682 for selectors that pick no Python check, such as a past run whose checks all passed.

use crate::check_command::constants::SELECTION_CODE;
use crate::check_command::errors::CheckSelectionError;

/// C682 naming `selectors`, which select no Python check.
#[must_use]
pub fn no_checks_error(selectors: &[String]) -> CheckSelectionError {
    CheckSelectionError {
        code: SELECTION_CODE,
        message: format!(
            "sqb check selectors select no Python checks, so there is nothing to run: {}",
            selectors.join(" ")
        ),
    }
}
