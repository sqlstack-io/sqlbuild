//! A phase's line: `Rules  START` where no spinner shows it, then `✓ Rules  (1.20s)  212 rules, 0 findings` on a terminal or `Rules  OK  (1.20s)  212 rules, 0 findings` elsewhere.

use crate::cli_text::main::format_phase_line::format_phase_line;
use crate::cli_text::models::CliStyle;

/// `<name>  START` without an end, else the phase's name, outcome, time and facts as a terminal or a plain stream shows them.
#[must_use]
pub fn phase_line(
    name: &str,
    end: Option<(bool, f64, &str)>,
    (tty, style): (bool, CliStyle),
) -> String {
    let Some((ok, seconds, facts)) = end else {
        return format!("{name}  {}", style.status("START"));
    };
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
