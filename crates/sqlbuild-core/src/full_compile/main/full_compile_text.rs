//! What a full compile's reason says, with this compile's detail.

use crate::full_compile::constants::FULL_COMPILE_DETAIL as DETAIL;
use crate::full_compile::models::FullCompile;

/// The reason's text with its detail in place of `{}`, or after it when the text has no place for one.
#[must_use]
pub fn full_compile_text(full: &FullCompile) -> String {
    let text: &str = full.reason.text;
    match &full.detail {
        Some(detail) if text.contains(DETAIL) => text.replacen(DETAIL, detail, 1),
        Some(detail) => format!("{text}: {detail}"),
        None => text.to_owned(),
    }
}
