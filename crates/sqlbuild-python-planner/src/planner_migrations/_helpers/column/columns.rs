//! Convert projection facts and construct the existing Python hint models.

use sqlbuild_python_base::python_entry;
use std::collections::BTreeSet;

use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyTuple};

use sqlbuild_analysis::planner_migrations::main::{
    identical_renames as native_renames, rename_hints as native_hints,
};
use sqlbuild_analysis::planner_migrations::models::Projection;

use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;

fn projections(shape: &Bound<'_, PyAny>) -> PyResult<Vec<Projection>> {
    let mut result: Vec<Projection> = Vec::new();
    for item in native_field(shape, "projections")?.try_iter()? {
        let item = item?;
        result.push(Projection {
            name: native_field(&item, "name")?.extract()?,
            key: native_field(&item, "key")?.extract()?,
            expression: native_field(&item, "expression")?.extract()?,
            references: native_field(&item, "references")?.extract()?,
        });
    }
    Ok(result)
}

const IDENTICAL_RENAMES_OPTIONS: (&[&str], &[&str]) = (
    &[
        "previous",
        "current",
        "excluded",
        "declared",
        "input_columns",
    ],
    &[],
);

/// Unique automatic column renames whose full query change is explained.
#[python_entry("identical_renames", keywords = IDENTICAL_RENAMES_OPTIONS)]
pub(crate) fn identical_renames<'py>(
    (previous, current): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (excluded, declared): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    input_columns: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let py: Python<'py> = previous.py();
    let previous = previous.clone();
    let current = current.clone();
    let excluded: BTreeSet<String> = excluded.clone().extract()?;
    let previous_projections = projections(&previous)?;
    let current_projections = projections(&current)?;
    let mut proof = |pairs: &[(String, String)]| -> PyResult<bool> {
        let renames = PyDict::new(py);
        for item in declared.call_method0("items")?.try_iter()? {
            let item = item?;
            renames.set_item(item.get_item(0)?, item.get_item(1)?)?;
        }
        for (old, new) in pairs {
            renames.set_item(old, new)?;
        }
        crate::planner_migrations::_helpers::projections::query_shapes::explain(
            &previous,
            &current,
            &renames.into_any(),
            input_columns,
        )
    };
    PyTuple::new(
        py,
        native_renames::identical_renames(
            (&previous_projections, &current_projections),
            &excluded,
            &mut proof,
        )?,
    )
}

const RENAME_HINTS_OPTIONS: (&[&str], &[&str]) = (
    &[
        "model_name",
        "previous",
        "current",
        "excluded",
        "live_columns",
    ],
    &[],
);

/// Explicit migration hints for newly added columns resembling removed live columns.
#[python_entry("rename_hints", keywords = RENAME_HINTS_OPTIONS)]
pub(crate) fn rename_hints<'py>(
    model_name: &Bound<'py, PyAny>,
    (previous, current): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (excluded, live_columns): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyTuple>> {
    let py: Python<'py> = model_name.py();
    let previous = previous.clone();
    let current = current.clone();
    let hints = native_hints::rename_hints(
        (&projections(&previous)?, &projections(&current)?),
        &excluded.clone().extract()?,
        &live_columns.clone().extract()?,
        native_field(&previous, "body")?.eq(native_field(&current, "body")?)?,
    );
    let mut result: Vec<Bound<'py, PyAny>> = Vec::new();
    for hint in hints {
        result.push(new_record_with(
            py,
            RecordId::ColumnRenameHint,
            &[
                ("model_name", model_name.clone()),
                (
                    "added_column",
                    hint.added_column.into_pyobject(py)?.into_any(),
                ),
                (
                    "candidate_columns",
                    PyTuple::new(py, hint.candidate_columns)?.into_any(),
                ),
                (
                    "identical",
                    hint.identical.into_pyobject(py)?.to_owned().into_any(),
                ),
            ],
        )?);
    }
    PyTuple::new(py, result)
}
