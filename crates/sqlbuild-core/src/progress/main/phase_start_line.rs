//! The line that starts a phase where no spinner shows it: `Rules  START`.

use crate::cli_text::models::CliStyle;

/// `<name>  START`, the start of a phase on a stream that is not a terminal.
#[must_use]
pub fn phase_start_line(name: &str, style: CliStyle) -> String {
    format!("{name}  {}", style.status("START"))
}
