//! The rules phase's end, with its counts per group of rules.

use crate::rules::constants::{CPU_MEASURE, RULES_PHASE};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::build_progress::models::PhaseProgress;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_rules::custom_host_pool::constants::CUSTOM_RULE_KEY_PREFIX;
use sqlbuild_rules::rule_results::main::format_rules_progress::format_rules_progress;
use sqlbuild_rules::rule_results::models::RulesBreakdown;

/// The end of the rules phase: its wall time, totals and lines per group; `--verbose` adds the slowest rules and stages.
pub fn rules_progress(
    elapsed_seconds: f64,
    result: &Bound<'_, PyAny>,
    (note_skipped_rules, verbose): (bool, bool),
) -> PyResult<PhaseProgress> {
    let skipped: Option<Vec<String>> = if note_skipped_rules {
        Some(field(result, "skipped_type_proof_rules")?.extract()?)
    } else {
        None
    };
    let custom_rules: Vec<(String, String)> = field(result, "custom_rules")?.extract()?;
    let (mut built_in_findings, mut custom_findings): (usize, usize) = (0, 0);
    for finding in field(result, "findings")?.try_iter()? {
        let code: String = field(&finding?, "code")?.extract()?;
        if custom_rules.iter().any(|(custom, _)| *custom == code) {
            custom_findings += 1;
        } else {
            built_in_findings += 1;
        }
    }
    let breakdown: Option<RulesBreakdown> = if verbose {
        Some(rules_breakdown(result, &custom_rules)?)
    } else {
        None
    };
    let (facts, details): (String, Vec<String>) = format_rules_progress(
        (
            field(result, "built_in_ms")?.extract()?,
            field(result, "built_in_rule_count")?.extract()?,
            built_in_findings,
        ),
        (
            field(result, "custom_ms")?.extract()?,
            custom_rules.len(),
            custom_findings,
        ),
        skipped.as_deref(),
        breakdown.as_ref(),
    );
    Ok(PhaseProgress {
        name: RULES_PHASE.to_owned(),
        seconds: Some(elapsed_seconds),
        facts,
        failed: false,
        details,
    })
}

/// Each project rule's CPU time from `custom_rule_timings`, and the built-in stages that took any time.
fn rules_breakdown(
    result: &Bound<'_, PyAny>,
    custom_rules: &[(String, String)],
) -> PyResult<RulesBreakdown> {
    let timings: Vec<(String, i64)> = field(result, "custom_rule_timings")?.extract()?;
    let cpu_ms = |code: &str| -> i64 {
        let key: String = format!("{CUSTOM_RULE_KEY_PREFIX}{code}{CPU_MEASURE}");
        timings
            .iter()
            .find(|(name, _)| *name == key)
            .map_or(0, |(_, ms)| *ms)
    };
    let stages: Vec<(String, i64)> = field(result, "built_in_stages")?.extract()?;
    Ok(RulesBreakdown {
        custom: custom_rules
            .iter()
            .map(|(code, name)| (code.clone(), name.clone(), cpu_ms(code)))
            .collect(),
        stages: stages.into_iter().filter(|(_, ms)| *ms > 0).collect(),
    })
}
