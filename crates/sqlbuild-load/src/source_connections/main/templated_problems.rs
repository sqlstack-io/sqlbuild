//! SQLLoad's problems with source connections whose settings were written as templates.

use crate::source_connections::_helpers::problems::{explained, waits};
use crate::source_connections::models::TemplatedSetting;

/// `problems` without those that quote a `templated` setting whose value wasn't known, which wait for the load to connect, each about a known one naming the template it was read from.
pub fn templated_problems(problems: Vec<String>, templated: &[TemplatedSetting]) -> Vec<String> {
    problems
        .into_iter()
        .filter(|problem| !waits(problem, templated))
        .map(|problem| explained(problem, templated))
        .collect()
}
