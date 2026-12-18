//! The reason the compile JSON records under a name.

use crate::full_compile::constants::FULL_COMPILE_REASONS;
use crate::full_compile::models::FullCompileReason;

/// The reason named `name`, if there is one.
#[must_use]
pub fn named_full_compile_reason(name: &str) -> Option<FullCompileReason> {
    FULL_COMPILE_REASONS
        .iter()
        .find(|reason| reason.name == name)
        .copied()
}
