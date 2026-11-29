//! The rules phase facts and its lines per group of rules.

use crate::rule_results::main::format_skipped_rules::format_skipped_rules;

/// `212 rules, 3 findings` for the whole phase, then a line per group when the project has rules of its own, and the skipped note.
pub fn format_rules_progress(
    built_in: (i64, usize, usize),
    custom: (i64, usize, usize),
    skipped_rules: Option<&[String]>,
) -> (String, Vec<String>) {
    let facts: String = counts(built_in.1 + custom.1, built_in.2 + custom.2);
    let mut details: Vec<String> = Vec::new();
    if custom.1 > 0 {
        for (label, (ms, rules, findings)) in
            [("built-in rules", built_in), ("project rules", custom)]
        {
            details.push(format!(
                "{label}  ({:.2}s)  {}",
                ms as f64 / 1000.0,
                counts(rules, findings)
            ));
        }
    }
    details.extend(skipped_rules.and_then(format_skipped_rules));
    (facts, details)
}

fn counts(rules: usize, findings: usize) -> String {
    let rule_noun: &str = if rules == 1 { "rule" } else { "rules" };
    let finding_noun: &str = if findings == 1 { "finding" } else { "findings" };
    format!("{rules} {rule_noun}, {findings} {finding_noun}")
}
