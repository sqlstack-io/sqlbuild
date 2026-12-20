//! A metric filter's shape: no blank or missing conditions, and a stage filter that drops or replaces.

use crate::semantic_files::models::{FilterEntry, MetricEntry, OneOrMany};

/// Why `metric`'s filter cannot be read, if it cannot.
pub(crate) fn filter_problem(metric: &MetricEntry) -> Option<String> {
    match metric.filter.as_ref()? {
        FilterEntry::Rows(conditions) => {
            let conditions: &[String] = match conditions {
                OneOrMany::One(condition) => std::slice::from_ref(condition),
                OneOrMany::Many(conditions) => conditions,
            };
            blank(conditions).then(|| "has a blank or empty filter".to_owned())
        }
        FilterEntry::Stage(_) if metric.agg.is_some() => Some(
            "aggregates rows, so its filter is a row condition such as \"status = 'paid'\"; \
             drop or replace query filters in a metric that sets metric = \"<this metric>\""
                .to_owned(),
        ),
        FilterEntry::Stage(stage) if stage.drop.is_some() && stage.replace.is_some() => {
            Some("filter takes drop or replace, not both".to_owned())
        }
        FilterEntry::Stage(stage) => {
            let lists = [&stage.drop, &stage.replace, &stage.extend];
            let set: Vec<&Vec<String>> = lists.into_iter().flatten().collect();
            (set.is_empty() || set.iter().any(|list| blank(list)))
                .then(|| "has a blank or empty filter".to_owned())
        }
    }
}

/// Whether `conditions` is empty or holds a blank one.
fn blank(conditions: &[String]) -> bool {
    conditions.is_empty()
        || conditions
            .iter()
            .any(|condition| condition.trim().is_empty())
}
