//! The rules phase's end, with its counts per group of rules.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::build_progress::models::PhaseProgress;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_rules::rule_results::main::format_rules_progress::format_rules_progress;

/// The phase that evaluates Rules, as progress names it.
pub const RULES_PHASE: &str = "Rules";

/// The end of the rules phase: its wall time, totals and lines per group of rules.
pub fn rules_progress(
    elapsed_seconds: f64,
    result: &Bound<'_, PyAny>,
    note_skipped_rules: bool,
) -> PyResult<PhaseProgress> {
    let skipped: Option<Vec<String>> = if note_skipped_rules {
        Some(field(result, "skipped_type_proof_rules")?.extract()?)
    } else {
        None
    };
    let custom_codes: Vec<String> = field(result, "custom_rule_codes")?.extract()?;
    let (mut built_in_findings, mut custom_findings): (usize, usize) = (0, 0);
    for finding in field(result, "findings")?.try_iter()? {
        let code: String = field(&finding?, "code")?.extract()?;
        if custom_codes.contains(&code) {
            custom_findings += 1;
        } else {
            built_in_findings += 1;
        }
    }
    let (facts, details): (String, Vec<String>) = format_rules_progress(
        (
            field(result, "built_in_ms")?.extract()?,
            field(result, "built_in_rule_count")?.extract()?,
            built_in_findings,
        ),
        (
            field(result, "custom_ms")?.extract()?,
            custom_codes.len(),
            custom_findings,
        ),
        skipped.as_deref(),
    );
    Ok(PhaseProgress {
        name: RULES_PHASE.to_owned(),
        seconds: Some(elapsed_seconds),
        facts,
        failed: false,
        details,
    })
}
