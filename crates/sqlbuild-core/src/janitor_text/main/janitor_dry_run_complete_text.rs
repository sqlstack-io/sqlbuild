//! The close of a janitor `--dry-run`, with an unambiguous nothing-changed state.

use crate::cli_text::models::CliStyle;

/// `Dry run: nothing was changed.` and how to apply the plan.
#[must_use]
pub fn janitor_dry_run_complete_text(style: CliStyle) -> String {
    format!(
        "{}\nRerun without `--dry-run` to apply it.\n",
        style.success("Dry run: nothing was changed.")
    )
}
