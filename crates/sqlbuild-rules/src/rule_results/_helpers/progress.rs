//! The pieces of the rules phase lines: times, counts, the slowest project rules and the built-in stages.

use crate::rule_results::constants::SLOWEST_RULES;

/// `4.81s` for 4,810 milliseconds.
pub(crate) fn seconds(ms: i64) -> String {
    format!("{:.2}s", ms as f64 / 1000.0)
}

/// `  XSQBR012  folder_capacity  4.81s` for the slowest project rules, slowest first.
pub(crate) fn slowest_rules(rules: &[(String, String, i64)]) -> Vec<String> {
    let mut slowest: Vec<&(String, String, i64)> = rules.iter().collect();
    slowest.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.0.cmp(&right.0)));
    slowest.truncate(SLOWEST_RULES);
    let code_width: usize = slowest.iter().map(|rule| rule.0.len()).max().unwrap_or(0);
    let name_width: usize = slowest.iter().map(|rule| rule.1.len()).max().unwrap_or(0);
    let times: Vec<String> = slowest.iter().map(|rule| seconds(rule.2)).collect();
    let time_width: usize = times.iter().map(String::len).max().unwrap_or(0);
    slowest
        .iter()
        .zip(&times)
        .map(|((code, name, _), time)| {
            format!("  {code:<code_width$}  {name:<name_width$}  {time:>time_width$}")
        })
        .collect()
}

/// `  per-model rules  2.80s` for each built-in stage that ran.
pub(crate) fn stage_lines(stages: &[(String, i64)], indent: &str) -> Vec<String> {
    let width: usize = stages.iter().map(|stage| stage.0.len()).max().unwrap_or(0);
    let times: Vec<String> = stages.iter().map(|stage| seconds(stage.1)).collect();
    let time_width: usize = times.iter().map(String::len).max().unwrap_or(0);
    stages
        .iter()
        .zip(&times)
        .map(|((name, _), time)| format!("{indent}{name:<width$}  {time:>time_width$}"))
        .collect()
}

/// `212 rules, 3 findings`.
pub(crate) fn counts(rules: usize, findings: usize) -> String {
    let rule_noun: &str = if rules == 1 { "rule" } else { "rules" };
    let finding_noun: &str = if findings == 1 { "finding" } else { "findings" };
    format!("{rules} {rule_noun}, {findings} {finding_noun}")
}
