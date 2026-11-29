//! The note after the rows about items that stopped running locally: moved to the warehouse in `auto`, not run with `--run-on local`.

use crate::cli_text::main::format_count_noun::format_count_noun;
use crate::cli_text::models::CliStyle;
use crate::run_output::_helpers::causes::cause_list;
use crate::run_output::models::HeaderCause;

/// A blank line, then `  note: N tests <outcome>: <causes> (--verbose for why)`, such as `moved to the warehouse while running`.
#[must_use]
pub fn render_moved_note(
    (moved, outcome): (usize, &str),
    causes: &[HeaderCause],
    (singular, plural): (&str, &str),
    style: CliStyle,
) -> String {
    let items: String = format_count_noun(
        i64::try_from(moved).unwrap_or(i64::MAX),
        singular,
        Some(plural),
    );
    let note: String = format!(
        "{items} {outcome}: {} (--verbose for why)",
        cause_list(causes)
    );
    format!("\n  {} {}\n", style.value("note:"), style.muted(&note))
}
