//! The one line a full compile prints to say why it compiles the whole project.

use crate::full_compile::constants::WARNING_NAMED_FILES as NAMED_FILES;
use crate::full_compile::main::full_compile_text::full_compile_text;
use crate::full_compile::models::{FullCompile, FullCompileCause};

/// `Full compile: <reason>` for an expected reason; for an unexpected one, a warning naming the `edited` files.
#[must_use]
pub fn full_compile_line(full: &FullCompile, edited: &[String]) -> String {
    let text: String = full_compile_text(full);
    if full.reason.cause == FullCompileCause::Expected {
        return format!("Full compile: {text}");
    }
    if edited.is_empty() {
        return format!("Warning: full compile: {text}");
    }
    let named: String = edited[..edited.len().min(NAMED_FILES)].join(", ");
    let files: String = match edited.len().saturating_sub(NAMED_FILES) {
        0 => named,
        1 => format!("{named} and 1 other file"),
        rest => format!("{named} and {rest} other files"),
    };
    format!("Warning: full compile after editing {files}: {text}")
}
