//! The table and column comments a plan entry writes, and whether they differ from the recorded ones.

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyString, PyTuple};
use serde_json::{Value, json};
use sqlbuild_analysis::analysis_route::main::stored_column_name::stored_column_name;
use sqlbuild_analysis::planner_changes::main::recorded_metadata_hash::recorded_metadata_hash;
use sqlbuild_analysis::planner_changes::main::with_metadata_hash::with_metadata_hash;
use sqlbuild_core::fingerprint_identity::constants::COMMENTS_METADATA_KEY;
use sqlbuild_core::fingerprint_identity::main::stable_identity_hash::stable_identity_hash;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_sqltext::resolution::main::unquoted_column_name::unquoted_column_name;

/// The change kind of a model whose relation a migration handed over.
const RENAMED_CHANGE_KIND: &str = "renamed";

/// Dialects whose comments were hashed before they were written, so their hash marks the change.
const LATE_COMMENT_WRITERS: [&str; 5] =
    ["bigquery", "clickhouse", "databricks", "snowflake", "tsql"];

/// A relation's comments as `(table comment, (stored column name, comment) per declared column)`.
pub(crate) type Comments = (Option<String>, Vec<(String, Option<String>)>);

/// The comments `schema_entry` describes, with column names as `dialect` stores them; none for a missing entry.
pub(crate) fn described_comments(
    schema_entry: &Bound<'_, PyAny>,
    dialect: Option<&str>,
) -> PyResult<Comments> {
    if schema_entry.is_none() {
        return Ok((None, Vec::new()));
    }
    let mut columns: Vec<(String, Option<String>)> = Vec::new();
    for column in native_field(schema_entry, "columns")?.try_iter()? {
        let column = column?;
        let name: String = native_field(&column, "name")?.extract()?;
        let written: &str = unquoted_column_name(&name);
        columns.push((
            stored_column_name(dialect, written, written.len() != name.len()),
            description(&column)?,
        ));
    }
    columns.sort_by(|left, right| left.0.cmp(&right.0));
    Ok((description(schema_entry)?, columns))
}

/// The hash of the described parts of `comments` in `dialect`; none when nothing is described.
pub(crate) fn comments_hash((table, columns): &Comments, dialect: Option<&str>) -> Option<String> {
    let described: Vec<Value> = columns.iter().filter_map(described_column).collect();
    if table.is_none() && described.is_empty() {
        return None;
    }
    let mut hashed: Value = json!({"columns": described, "table": table});
    if dialect.is_some_and(|dialect| LATE_COMMENT_WRITERS.contains(&dialect)) {
        hashed["written"] = Value::Bool(true);
    }
    Some(stable_identity_hash(&hashed.to_string()))
}

/// `(table_comment, column_comments, comments_changed, fingerprint_metadata_json)` of a model entry; the metadata records the comments' hash.
pub(crate) fn planned_comments<'py>(
    model: &Bound<'py, PyAny>,
    change_result: &Bound<'py, PyAny>,
    (enabled, dialect): (bool, Option<&str>),
) -> PyResult<[Bound<'py, PyAny>; 4]> {
    let py: Python<'py> = model.py();
    let metadata: Bound<'py, PyAny> = native_field(change_result, "fingerprint_metadata_json")?;
    if !enabled {
        return comment_fields(py, &(None, Vec::new()), false, metadata);
    }
    let comments: Comments = described_comments(
        &sqlbuild_python_project::compiled_views::main::compiled_models::schema_entry::schema_entry(
            model,
        )?,
        dialect,
    )?;
    let hash: Option<String> = comments_hash(&comments, dialect);
    let previous: Option<String> =
        native_field(change_result, "previous_metadata_json")?.extract()?;
    let handed_over: bool = native_field(&native_field(change_result, "change_kind")?, "value")?
        .extract::<String>()?
        == RENAMED_CHANGE_KIND;
    let changed: bool = previous.is_some()
        && (recorded_metadata_hash(previous.as_deref(), COMMENTS_METADATA_KEY) != hash
            || handed_over && hash.is_some());
    let metadata: Bound<'py, PyAny> = match &hash {
        Some(hash) => PyString::new(
            py,
            &with_metadata_hash(&metadata.extract::<String>()?, COMMENTS_METADATA_KEY, hash),
        )
        .into_any(),
        None => metadata,
    };
    comment_fields(py, &comments, changed, metadata)
}

/// The entry fields `(table_comment, column_comments)` of `comments`.
pub(crate) fn comment_values<'py>(
    py: Python<'py>,
    (table, columns): &Comments,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let columns: Vec<Bound<'py, PyTuple>> = columns
        .iter()
        .map(|column| {
            PyTuple::new(
                py,
                [
                    column.0.clone().into_pyobject(py)?.into_any(),
                    column.1.clone().into_pyobject(py)?,
                ],
            )
        })
        .collect::<PyResult<_>>()?;
    Ok((
        table.clone().into_pyobject(py)?,
        PyTuple::new(py, columns)?.into_any(),
    ))
}

fn comment_fields<'py>(
    py: Python<'py>,
    comments: &Comments,
    changed: bool,
    metadata: Bound<'py, PyAny>,
) -> PyResult<[Bound<'py, PyAny>; 4]> {
    let (table, columns) = comment_values(py, comments)?;
    Ok([
        table,
        columns,
        changed.into_pyobject(py)?.to_owned().into_any(),
        metadata,
    ])
}

/// The entry fields `(table_comment, column_comments)` of a seed in `project`; empty when comments are off.
pub(crate) fn seed_comments<'py>(
    project: &Bound<'py, PyAny>,
    seed: &Bound<'py, PyAny>,
    column_dialect: Option<&str>,
) -> PyResult<[(&'static str, Bound<'py, PyAny>); 2]> {
    let py: Python<'py> = seed.py();
    let comments: Comments =
        if native_field(&native_field(project, "settings")?, "warehouse_comments")?.is_truthy()? {
            described_comments(
            &sqlbuild_python_project::resource_views::main::seed_reads::schema_entry::schema_entry(
                seed,
            )?,
            column_dialect,
        )?
        } else {
            (None, Vec::new())
        };
    let (table, columns) = comment_values(py, &comments)?;
    Ok([("table_comment", table), ("column_comments", columns)])
}

/// `[name, comment]` of a described column.
fn described_column((name, text): &(String, Option<String>)) -> Option<Value> {
    text.as_ref().map(|text| json!([name, text]))
}

/// A description that says something, else none.
fn description(record: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    let text: Option<String> = native_field(record, "description")?.extract()?;
    Ok(text.filter(|text| !text.trim().is_empty()))
}
