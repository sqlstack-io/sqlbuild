//! Detect changes and build a plan entry and warnings for a single model.

use crate::planner_changes::main::detect_model_changes::detect_model_changes;
use crate::planner_entries::_helpers::entries::model_entries::ContextReads;
use crate::planner_entries::_helpers::entries::model_entries::ModelPlanRequest;
use crate::planner_entries::_helpers::entries::model_entries::plan_model_from_change;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

const PLAN_MODEL_OPTIONS: (&[&str], &[&str]) = (
    &[
        "model",
        "snapshot",
        "dialect",
        "context",
        "sql_analysis_enabled",
        "query_change_tracking",
        "full_refresh",
        "cursor_overrides",
    ],
    &["external_sql_reference_resolver"],
);

/// Detect changes and build a plan entry and warnings for a single model.
#[python_entry("plan_model", keywords = PLAN_MODEL_OPTIONS)]
pub fn plan_model<'py>(
    (model, snapshot): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (dialect, context): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (sql_analysis_enabled, query_change_tracking, full_refresh): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (cursor_overrides, external_sql_reference_resolver): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let py: Python<'py> = model.py();
    let model = model.clone();
    let snapshot = snapshot.clone();
    let change_result = detect_model_changes(
        (&model, &snapshot),
        (sql_analysis_enabled, query_change_tracking, full_refresh),
        (&py.None().into_bound(py), &py.None().into_bound(py)),
        (&py.None().into_bound(py), &py.None().into_bound(py)),
    )?;
    let overrides = cursor_overrides.clone();
    plan_model_from_change(&ModelPlanRequest {
        model,
        snapshot,
        context: &ContextReads::of(
            context.clone(),
            Dialect::passed(dialect.clone())?,
            external_sql_reference_resolver.clone(),
        )?,
        sql_analysis_enabled: sql_analysis_enabled.is_truthy()?,
        full_refresh: full_refresh.is_truthy()?,
        overrides: (
            native_field(&overrides, "start_cursor_override")?,
            native_field(&overrides, "end_cursor_override")?,
        ),
        change_result,
        protect_full_refresh: true,
        warehouse_comments: false,
    })
}
