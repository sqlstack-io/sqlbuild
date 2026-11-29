//! The line `sqb rules run` ends with: what ran, how long it took, and its findings.

/// `XSQBR012 folder_capacity  4.81s  0 findings` for one rule, or `SQBR  137 rules  0.68s  2 findings` for a family.
pub fn format_rule_run_line(
    (selector, rules): (&str, &[(String, String)]),
    elapsed_ms: i64,
    findings: usize,
) -> String {
    let ran: String = match rules {
        [(code, name)] => format!("{code} {name}"),
        _ => format!("{selector}  {} rules", rules.len()),
    };
    let noun: &str = if findings == 1 { "finding" } else { "findings" };
    format!(
        "{ran}  {:.2}s  {findings} {noun}",
        elapsed_ms as f64 / 1000.0
    )
}
