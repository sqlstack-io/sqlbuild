//! The rules phase facts and its lines per group of rules.

use crate::rule_results::_helpers::progress::{counts, seconds, slowest_rules, stage_lines};
use crate::rule_results::constants::ALONGSIDE_NOTE;
use crate::rule_results::main::format_skipped_rules::format_skipped_rules;
use crate::rule_results::models::RulesBreakdown;

/// `212 rules, 3 findings` for the whole phase, then `project rules  14 rules  7.94s` per group when the project has rules, `--verbose`'s breakdown, and the skipped note.
pub fn format_rules_progress(
    built_in: (i64, usize, usize),
    custom: (i64, usize, usize),
    skipped_rules: Option<&[String]>,
    verbose: Option<&RulesBreakdown>,
) -> (String, Vec<String>) {
    let facts: String = counts(built_in.1 + custom.1, built_in.2 + custom.2);
    let mut details: Vec<String> = Vec::new();
    if custom.1 > 0 {
        let groups: [(&str, (i64, usize, usize)); 2] =
            [("project rules", custom), ("built-in rules", built_in)];
        let count_width: usize = groups
            .iter()
            .map(|(_, (_, rules, _))| rules.to_string().len())
            .max()
            .unwrap_or(1);
        let times: Vec<String> = groups.iter().map(|(_, (ms, _, _))| seconds(*ms)).collect();
        let time_width: usize = times.iter().map(String::len).max().unwrap_or(0);
        for (index, ((label, (_, rules, _)), time)) in groups.iter().zip(&times).enumerate() {
            let noun: &str = if *rules == 1 { "rule " } else { "rules" };
            let alongside: &str = if index == 0 { ALONGSIDE_NOTE } else { "" };
            details.push(format!(
                "{label:<14}  {rules:>count_width$} {noun}  {time:>time_width$}{alongside}"
            ));
            if let Some(breakdown) = verbose {
                details.extend(if index == 0 {
                    slowest_rules(&breakdown.custom)
                } else {
                    stage_lines(&breakdown.stages, "  ")
                });
            }
        }
    } else if let Some(breakdown) = verbose {
        details.extend(stage_lines(&breakdown.stages, ""));
    }
    details.extend(skipped_rules.and_then(format_skipped_rules));
    (facts, details)
}
