//! A comma-separated list of SQL string literals.

/// `values` as SQL string literals separated by commas, for an `IN (...)` list.
pub fn text_literals<S: AsRef<str>>(values: &[S]) -> String {
    values
        .iter()
        .map(|value| format!("'{}'", value.as_ref().replace('\'', "''")))
        .collect::<Vec<String>>()
        .join(", ")
}
