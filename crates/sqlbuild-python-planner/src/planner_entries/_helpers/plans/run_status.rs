//! Run hooks with `__run_failed()` bound to the run's outcome, as the dialect writes a boolean.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyTuple};
use sqlbuild_core::models::SqlValue;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced_keywords::replaced_keywords;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::authored_values::main::sql_value::sql_value;
use sqlbuild_python_front::authored_values::models::SqlValueClasses;
use sqlbuild_python_front::sqltext::models::LexicalSyntaxInput;
use sqlbuild_sqltext::sql_scan::main::dialect_non_code_ranges::dialect_non_code_ranges;

/// `hooks` with `__run_failed()` in each SQL hook bound to `failed`, so the executor only picks a variant.
pub(crate) fn with_run_status<'py>(
    hooks: &Bound<'py, PyAny>,
    (dialect, syntax): (&Bound<'py, Dialect>, &Bound<'py, PyAny>),
    failed: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py = hooks.py();
    let value = sql_value(&SqlValue::Boolean(failed), &SqlValueClasses::load(py)?)?;
    let literal: String =
        call_with(&dialect.syntax("render_typed_scalar")?, &[("value", value)])?.extract()?;
    let syntax: LexicalSyntaxInput = native_field(syntax, "native_mapping")?.extract()?;
    let sql = record_class(py, RecordId::SqlHookEntry)?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for entry in hooks.try_iter()? {
        let entry = entry?;
        if !entry.is_instance(&sql)? {
            entries.push(entry);
            continue;
        }
        let statement: String = native_field(&entry, "statement")?.extract()?;
        let changes = PyDict::new(py);
        changes.set_item(
            "statement",
            render_run_status(&statement, &syntax, &literal),
        )?;
        entries.push(replaced_keywords(&entry, &changes)?);
    }
    Ok(PyTuple::new(py, entries)?.into_any())
}

/// Replace `__run_failed()` with `literal` only in executable SQL, preserving quoted text and comments.
fn render_run_status(sql: &str, syntax: &LexicalSyntaxInput, literal: &str) -> String {
    let protected = dialect_non_code_ranges(sql, &syntax.clone().into());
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
    output
}
