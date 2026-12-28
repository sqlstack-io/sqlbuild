//! The text of an error that stopped `sqb compile` before it wrote anything, ending with the line that says so.

use crate::compile_command::constants::COMPILE_NOTHING_WRITTEN;
use sqlbuild_core::cli_text::main::format_phase_line::format_phase_line;
use sqlbuild_core::cli_text::models::CliStyle;

/// The text of an error that stopped `sqb compile` before it wrote anything, ending with the line that says so, since `target/` still holds the previous compile.
#[inline]
pub fn with_nothing_written(text: String, style: CliStyle) -> String {
    format!(
        "{text}\n\n{}",
        format_phase_line(style, false, COMPILE_NOTHING_WRITTEN)
    )
}
