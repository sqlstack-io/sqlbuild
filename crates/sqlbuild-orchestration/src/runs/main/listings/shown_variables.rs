//! Variables leave a run's or a job's settings and show by name, with their values only to a reader who may read them.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::declarations::models::ShownVariable;
use crate::runs::constants::VARS_SETTING;

/// `settings` without their variables, and those variables by name, each with its value when `values` is set; a job may declare them as JSON text.
pub(crate) fn shown_variables(
    mut settings: BTreeMap<String, Value>,
    values: bool,
) -> (BTreeMap<String, Value>, Vec<ShownVariable>) {
    let vars: Map<String, Value> = match settings.remove(VARS_SETTING) {
        Some(Value::Object(vars)) => vars,
        Some(Value::String(text)) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(vars)) => vars,
            _ => return (settings, Vec::new()),
        },
        _ => return (settings, Vec::new()),
    };
    let mut shown: Vec<ShownVariable> = vars
        .into_iter()
        .map(|(name, value)| ShownVariable {
            name,
            value: values.then_some(value),
        })
        .collect();
    shown.sort_by(|left, right| left.name.cmp(&right.name));
    (settings, shown)
}
