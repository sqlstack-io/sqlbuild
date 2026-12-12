//! What a build prints after it runs: warnings, failures, not run, skipped, failed, then the completion line last.

use crate::build_progress::_helpers::footer::{footer_sections, ignored_label, summary_counts};
use crate::build_progress::constants::{CHECKS_LABEL, FAILED};
use crate::build_progress::main::count_build_results::count_build_results;
use crate::build_progress::models::{
    BuildResultCounts, BuildResultText, PythonNodeText, StatusCounts,
};
use crate::cli_text::main::format_completion_line::format_completion_line;
use crate::cli_text::main::format_summary_footer::format_summary_footer;
use crate::cli_text::models::{CliStyle, CompletionState};

/// The build footer: sections, a `Checks` line of audits and tests, then the completion line of nodes.
#[must_use]
pub fn format_build_footer(
    result: &BuildResultText,
    python: &[PythonNodeText],
    elapsed: f64,
    style: CliStyle,
) -> String {
    let counts: BuildResultCounts = count_build_results(result, python);
    let (nodes, checks): (StatusCounts, StatusCounts) = (counts.nodes, counts.checks());
    let summary: String = format_summary_footer(
        style,
        &summary_counts(&nodes, &["PASS", "WARN", "FAIL", "SKIP", "TOTAL"]),
        Some(&format!("{elapsed:.2}s")),
    );
    let python_failed: bool = python.iter().any(|node| node.status == FAILED);
    let (state, label): (CompletionState, String) = if result.failed || python_failed {
        (CompletionState::Fail, "Completed with errors".to_owned())
    } else if checks.ignored > 0 {
        (CompletionState::Warn, ignored_label(checks.ignored))
    } else if result.warning_count > 0
        || result.unrecorded_fingerprints.is_some()
        || result.unreconciled_retention.is_some()
        || nodes.warn > 0
        || checks.warn > 0
    {
        (CompletionState::Warn, "Completed with warnings".to_owned())
    } else {
        (CompletionState::Ok, "Completed successfully".to_owned())
    };
    let mut lines: Vec<String> = footer_sections(result, python, style);
    lines.push(String::new());
    if checks.total() > 0 {
        let counts: String = format_summary_footer(
            style,
            &summary_counts(&checks, &["PASS", "WARN", "FAIL", "INSUFFICIENT", "TOTAL"]),
            None,
        );
        lines.push(format!("{}  {counts}", style.muted(CHECKS_LABEL)));
    }
    lines.push(format_completion_line(style, state, &label, Some(&summary)));
    lines.join("\n")
}
