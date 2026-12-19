//! SQLLoad's problems with source connections whose settings were written as templates.

use crate::source_connections::models::TemplatedSetting;

/// `problems` without those about a `templated` setting whose value wasn't known, which wait for the load to connect, and naming the template a known one was read from.
pub fn templated_problems(problems: Vec<String>, templated: &[TemplatedSetting]) -> Vec<String> {
    problems
        .into_iter()
        .filter_map(|problem| explained(problem, templated))
        .collect()
}

/// `problem` as reported: `None` when it is about a `templated` setting whose value wasn't known, else naming the template a known one was read from.
fn explained(problem: String, templated: &[TemplatedSetting]) -> Option<String> {
    let Some(setting) = templated.iter().find(|setting| {
        problem
            .strip_prefix(&format!(
                "[connections.{}] {}",
                setting.connection, setting.key
            ))
            .is_some_and(|rest| rest.starts_with([' ', '.']))
    }) else {
        return Some(problem);
    };
    setting
        .resolved
        .then(|| format!("{problem} (read from {})", setting.template))
}
