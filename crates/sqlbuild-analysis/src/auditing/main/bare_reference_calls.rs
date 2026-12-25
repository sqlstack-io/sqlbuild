//! Rewrite each `function("name")` call of some functions as the bare function name.

use crate::auditing::main::replace_reference_calls::replace_reference_calls;

/// `sql` with each `function("name")` call of `functions` as the bare `function`.
#[must_use]
pub fn bare_reference_calls(sql: &str, functions: &[&str]) -> String {
    functions.iter().fold(sql.to_owned(), |sql, function| {
        replace_reference_calls(&sql, function, |_| {
            Ok::<_, std::convert::Infallible>(Some((*function).to_owned()))
        })
        .unwrap_or_else(|never| match never {})
    })
}
