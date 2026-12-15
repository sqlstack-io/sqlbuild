//! What `--inspect` prints for scenarios: the run header, then the refusals unless on the warehouse.

use crate::cli_text::models::CliStyle;
use crate::run_on::main::render_refusal_report::render_refusal_report;
use crate::run_on::main::run_on_header::run_on_header;
use crate::run_on::models::{RunOn, RunOnDecision};
use crate::run_output::main::render_run_header::render_run_header;
use crate::run_output::models::RunHeader;

/// The header for `decisions` under `mode`, titled `title`, then the refusal report; none on the warehouse.
#[must_use]
pub fn render_run_on_inspection(
    decisions: &[RunOnDecision],
    mode: RunOn,
    (title, nouns): (&str, (&str, &str)),
    (columns, style): (usize, CliStyle),
) -> String {
    let header: RunHeader = run_on_header(decisions, (mode, true), (title, nouns));
    let refusals: String = if mode == RunOn::Warehouse {
        String::new()
    } else {
        render_refusal_report(
            decisions,
            (mode == RunOn::Local, true),
            nouns,
            (Some(columns), style),
        )
    };
    format!("\n{}{refusals}", render_run_header(&header, columns, style))
}
