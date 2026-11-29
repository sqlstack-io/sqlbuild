//! The line that ends a phase: `✓ Rules  (1.20s)  212 rules, 0 findings` on a terminal, `Rules  OK  (1.20s)  212 rules, 0 findings` elsewhere.

use crate::cli_text::main::format_phase_line::format_phase_line;
use crate::cli_text::models::CliStyle;

/// The phase's name, outcome, time and facts, as a terminal or a plain stream shows them.
#[must_use]
pub fn phase_end_line(
    name: &str,
    (ok, seconds, facts): (bool, f64, &str),
    (tty, style): (bool, CliStyle),
) -> String {
    let summary: String = [format!("({seconds:.2}s)"), facts.to_owned()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  ");
    if tty {
        return format_phase_line(style, ok, (name, &summary));
    }
    format!(
        "{name}  {}  {summary}",
        style.status(if ok { "OK" } else { "FAIL" })
    )
}
