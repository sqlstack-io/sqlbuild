//! The line closing a clone dry run.

use crate::cli_text::models::CliStyle;

/// `Dry run: <n> resource(s) planned; nothing was changed.`
#[must_use]
pub fn render_clone_dry_run_footer(total: usize, style: CliStyle) -> String {
    let plural: &str = if total == 1 { "" } else { "s" };
    style.muted(&format!(
        "Dry run: {total} resource{plural} planned; nothing was changed."
    ))
}
