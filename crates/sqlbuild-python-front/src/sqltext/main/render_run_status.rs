//! `__run_failed()` in a project hook's SQL, bound to the run's outcome.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_sqltext::sql_scan::main::dialect_non_code_ranges::dialect_non_code_ranges;

use crate::sqltext::models::LexicalSyntaxInput;

/// Replace `__run_failed()` with `literal`, the dialect's boolean for the outcome, only in executable SQL.
pub fn render_run_status(sql: &str, syntax: &Bound<'_, PyAny>, literal: &str) -> PyResult<String> {
    let input: LexicalSyntaxInput = native_field(syntax, "native_mapping")?.extract()?;
    let protected = dialect_non_code_ranges(sql, &input.into());
    let mut output = String::with_capacity(sql.len());
    let mut copied = 0;
    for (offset, call) in sql.match_indices("__run_failed()") {
        let range = protected.partition_point(|&(_, end)| end <= offset);
        if protected
            .get(range)
            .is_some_and(|&(start, _)| start <= offset)
            || sql[..offset]
                .ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '$'))
        {
            continue;
        }
        output.push_str(&sql[copied..offset]);
        output.push_str(literal);
        copied = offset + call.len();
    }
    output.push_str(&sql[copied..]);
    Ok(output)
}
