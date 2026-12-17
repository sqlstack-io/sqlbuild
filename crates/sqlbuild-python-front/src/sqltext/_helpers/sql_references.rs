//! Logical SQL references extracted natively under one adapter's lexical rules.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::PyTuple;
use pyo3::{IntoPyObject, IntoPyObjectExt, pyclass, pyfunction, pymethods};
use sqlbuild_python_base::positional_record;
use sqlbuild_sqltext::sql_references::main::extract_sql_references::extract_sql_references;
use sqlbuild_sqltext::sql_references::models::{
    InvalidReferenceCall, ReferenceExtraction, SqlReference,
};
use sqlbuild_sqltext::sql_scan::main::dialect_non_code_ranges::dialect_non_code_ranges;
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;

use crate::sqltext::models::LexicalSyntaxInput;
use sqlbuild_python_base::boundary::main::compiler_guard::compiler_guard;
use sqlbuild_python_base::records::main::construct::enum_from_value::enum_from_value;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;

pub(crate) const REFERENCE_CALL_SYNTAX_CODE: &str = "P012";

/// Bind the run outcome only in executable SQL, preserving quoted text and comments.
#[pyfunction]
#[pyo3(signature = (*, sql, syntax, failed))]
pub(crate) fn render_run_status(
    sql: &str,
    syntax: &Bound<'_, PyAny>,
    failed: bool,
) -> PyResult<String> {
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
        output.push_str(if failed { "TRUE" } else { "FALSE" });
        copied = offset + call.len();
    }
    output.push_str(&sql[copied..]);
    Ok(output)
}

positional_record! {
    into;
    /// `(kind, name, package, call_argument_count)` for one reference.
    struct ReferenceRow {
        kind: &'static str,
        name: String,
        package: Option<String>,
        call_argument_count: Option<usize>,
    }
}

positional_record! {
    into;
    /// `(kind, call, start, message, help, corrected_call)` for one rejected call.
    struct InvalidCallRow {
        kind: &'static str,
        call: String,
        start: usize,
        message: String,
        help: String,
        corrected_call: String,
    }
}
/// Python references and rejected calls of one scan.
type ScannedObjects<'py> = (Vec<Bound<'py, PyAny>>, Vec<Bound<'py, PyAny>>);
/// The references and rejected calls, or the scan error and its start.
type ExtractionRow = (
    Option<(Vec<ReferenceRow>, Vec<InvalidCallRow>)>,
    Option<(String, usize)>,
);

/// Extracts references under one adapter's lexical rules, read once per syntax.
#[pyclass(module = "sqlbuild._native", frozen)]
pub(crate) struct SqlReferenceScanner {
    syntax: LexicalSyntax,
}

#[pymethods]
impl SqlReferenceScanner {
    #[new]
    fn new(syntax: LexicalSyntaxInput) -> Self {
        Self {
            syntax: syntax.into(),
        }
    }

    /// Return `((references, rejected calls), None)` or `(None, (message, start))`.
    fn extract(&self, sql: &str) -> PyResult<ExtractionRow> {
        compiler_guard(|| {
            Ok(match extract_sql_references(sql, &self.syntax) {
                ReferenceExtraction::Extracted(scan) => (
                    Some((
                        scan.references.into_iter().map(reference_row).collect(),
                        scan.invalid_calls
                            .into_iter()
                            .map(invalid_call_row)
                            .collect(),
                    )),
                    None,
                ),
                ReferenceExtraction::Failed(failure) => {
                    (None, Some((failure.message, failure.start)))
                }
            })
        })
    }
}

fn reference_row(reference: SqlReference) -> ReferenceRow {
    ReferenceRow {
        kind: reference.kind,
        name: reference.name,
        package: reference.package,
        call_argument_count: reference.call_argument_count,
    }
}

fn invalid_call_row(call: InvalidReferenceCall) -> InvalidCallRow {
    InvalidCallRow {
        kind: call.kind,
        call: call.call,
        start: call.start,
        message: call.message,
        help: call.help,
        corrected_call: call.corrected_call,
    }
}

pub(crate) fn text<'py>(
    py: Python<'py>,
    value: impl IntoPyObject<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    value.into_bound_py_any(py)
}

/// The references and rejected calls `sql` holds as Python objects; a scan error raises.
pub(crate) fn scanned<'py>(
    py: Python<'py>,
    sql: &str,
    syntax: &Bound<'py, PyAny>,
) -> PyResult<ScannedObjects<'py>> {
    let input: LexicalSyntaxInput = native_field(syntax, "native_mapping")?.extract()?;
    let syntax: LexicalSyntax = input.into();
    let scan = match compiler_guard(|| Ok(extract_sql_references(sql, &syntax)))? {
        ReferenceExtraction::Extracted(scan) => scan,
        ReferenceExtraction::Failed(failure) => {
            let error: Bound<'py, PyAny> =
                error_class(py, ErrorId::CompileInput)?.call1((failure.message,))?;
            return Err(PyErr::from_value(error));
        }
    };
    let references: Vec<Bound<'py, PyAny>> = scan
        .references
        .into_iter()
        .map(|reference| {
            new_record_with(
                py,
                RecordId::CompileSqlReference,
                &[
                    (
                        "ref_kind",
                        enum_from_value(py, RecordId::SqlReferenceKind, reference.kind)?,
                    ),
                    ("ref_name", text(py, reference.name)?),
                    ("ref_package", text(py, reference.package)?),
                    (
                        "call_argument_count",
                        text(py, reference.call_argument_count)?,
                    ),
                    ("call_partitioned", text(py, reference.call_partitioned)?),
                ],
            )
        })
        .collect::<PyResult<_>>()?;
    let invalid_calls: Vec<Bound<'py, PyAny>> = scan
        .invalid_calls
        .into_iter()
        .map(|call| {
            new_record_with(
                py,
                RecordId::InvalidSqlReferenceCall,
                &[
                    (
                        "ref_kind",
                        enum_from_value(py, RecordId::SqlReferenceKind, call.kind)?,
                    ),
                    ("call", text(py, call.call)?),
                    ("start", text(py, call.start)?),
                    ("message", text(py, call.message)?),
                    ("help", text(py, call.help)?),
                    ("corrected_call", text(py, call.corrected_call)?),
                ],
            )
        })
        .collect::<PyResult<_>>()?;
    Ok((references, invalid_calls))
}

/// Valid references and rejected calls; a scan error raises unlocated.
#[pyfunction]
#[pyo3(signature = (*, sql, syntax))]
pub(crate) fn scan_sql_reference_calls<'py>(
    sql: &str,
    syntax: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = syntax.py();
    let (references, invalid_calls) = scanned(py, sql, syntax)?;
    new_record_with(
        py,
        RecordId::SqlReferenceScan,
        &[
            ("references", PyTuple::new(py, references)?.into_any()),
            ("invalid_calls", PyTuple::new(py, invalid_calls)?.into_any()),
        ],
    )
}
