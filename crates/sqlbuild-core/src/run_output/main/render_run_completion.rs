//! The last lines of a run: its detail lines, then the summary line, which is always last.

use crate::cli_text::main::format_completion_line::format_completion_line;
use crate::cli_text::main::format_summary_footer::format_summary_footer;
use crate::cli_text::models::{CliStyle, CompletionState};
use crate::run_output::_helpers::counts::summary_counts;
use crate::run_output::constants::{ERRORS_LABEL, MIDDLE_DOT, SUCCESS_LABEL};
use crate::run_output::models::RunCounts;

/// Dim details, then ✓ or ✗ with the counts, or yellow facts when only `not_run` items didn't run.
#[must_use]
pub fn render_run_completion(
    counts: &RunCounts,
    (details, not_run): (&[String], &[(usize, &str)]),
    elapsed: f64,
    style: CliStyle,
) -> String {
    let mut lines: Vec<String> = vec![String::new()];
    lines.extend(
        details
            .iter()
            .map(|detail| style.muted(&format!("  {detail}"))),
    );
    let incomplete: bool = counts.fail + counts.timeout == 0 && counts.not_run > 0;
    if incomplete && !not_run.is_empty() {
        let mut facts: Vec<String> = vec![format!("{} passed", counts.pass)];
        facts.extend(
            not_run
                .iter()
                .map(|(count, label)| format!("{count} {label}")),
        );
        facts.push("0 failed".to_owned());
        lines.push(format!(
            "{}  {}",
            style.warning(&facts.join(&format!(" {MIDDLE_DOT} "))),
            style.muted(&format!("({elapsed:.2}s)"))
        ));
        return format!("{}\n", lines.join("\n"));
    }
    let summary: String = format_summary_footer(
        style,
        &summary_counts(counts, true),
        Some(&format!("{elapsed:.2}s")),
    );
    let (state, label): (CompletionState, &str) = if counts.all_passed() {
        (CompletionState::Ok, SUCCESS_LABEL)
    } else {
        (CompletionState::Fail, ERRORS_LABEL)
    };
    lines.push(format_completion_line(style, state, label, Some(&summary)));
    format!("{}\n", lines.join("\n"))
}
