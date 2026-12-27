//! Model cursor orchestration over live warehouse snapshot facts.

use sqlbuild_host::entries::models::{AdapterHost, ExecutorHost};

use crate::plan_output::main::resolve_bounded_cursor_override::resolve_bounded_cursor_override;
use crate::planner_entries::models::ModelPlanContext;
use crate::planner_phases::main::inputs::class_field::class_field;
use crate::planner_resolution::_helpers::cursor::cursor_bounds::compute_cursor_bounds;
use crate::planner_resolution::_helpers::cursor::cursor_policies::future_cursor_config;
use crate::planner_resolution::_helpers::cursor::cursor_policies::start_cursor_config;
use crate::planner_resolution::_helpers::cursor::cursor_windows::cursor_inputs_without_rows;
use crate::planner_resolution::_helpers::cursor::cursor_windows::empty_cursor_window;
use crate::planner_resolution::_helpers::cursor::cursor_windows::empty_input_rebuild_refusal;
use crate::planner_resolution::_helpers::cursor::cursor_windows::unreadable_cursor_inputs_error;
use crate::planner_resolution::_helpers::cursor::cursor_windows::without_destination_cursor;
use crate::planner_resolution::_helpers::references::values::string;
use crate::planner_resolution::_helpers::safety::future_safety::resolve_future_cursor_safety;
use crate::planner_resolution::constants::CURSOR_START;
use crate::planner_resolution::models::ModelSqlRequest;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::{IntoPyObject, PyErr};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::cursor::main::scalars::parse_value::parse_value;
use sqlbuild_python_front::model_config::main::config::config_cursor_bound::config_cursor_bound;
use sqlbuild_python_front::model_config::main::config::config_text_object::config_text_object;
use sqlbuild_python_front::model_config::main::config::model_values::model_values;
use sqlbuild_python_project::compile_attachment::main::resolve_cursor_input_roles::resolve_cursor_input_roles;
use sqlbuild_python_project::compiled_views::main::compiled_models::name_object::name_object;
use sqlbuild_python_project::planner_phases::main::object::object;

fn config<'py>(model: &Bound<'py, PyAny>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = model.py();
    let values = model_values(model)?;
    let value: Option<Bound<'py, PyAny>> = if key == CURSOR_START {
        config_cursor_bound(py, &values, key)?
    } else {
        config_text_object(py, &values, key)?
    };
    Ok(value.unwrap_or_else(|| py.None().into_bound(py)))
}

/// Bounds the run resolves when it starts, as for inputs another node of the run produces.
pub(crate) fn unbounded(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let sentinel = host_entry(py, ExecutorHost::BoundSentinel)?;
    new_record_with(
        py,
        RecordId::CursorBounds,
        &[
            ("start", native_field(&sentinel, "START")?),
            ("end", native_field(&sentinel, "END")?),
        ],
    )
}

fn destination_exists(model: &Bound<'_, PyAny>, snapshot: &Bound<'_, PyAny>) -> PyResult<bool> {
    let relation = native_field(snapshot, "existing_relations")?
        .call_method1("get", (name_object(model)?,))?;
    if relation.is_none() {
        return Ok(false);
    }
    let destination =
        sqlbuild_python_project::compiled_views::main::compiled_models::destination::destination(
            model,
        )?;
    let key = call_with(
        &host_entry(model.py(), AdapterHost::RelationLookup)?.getattr("key")?,
        &[
            ("database", native_field(&destination, "database")?),
            ("schema", native_field(&destination, "schema")?),
            ("name", native_field(&destination, "name")?),
        ],
    )?;
    native_field(&relation, "identity")?.eq(key)
}

fn history_redirected(model: &Bound<'_, PyAny>, snapshot: &Bound<'_, PyAny>) -> PyResult<bool> {
    let target = native_field(snapshot, "target_relation")?;
    Ok(!target.is_none()
        && target.ne(native_field(
            &sqlbuild_python_project::compiled_views::main::compiled_models::destination::destination(model)?,
            "qualified_name",
        )?)?)
}

/// The rows a full refresh of a non-microbatch cursor model reads: from its `cursor_start` floor, as its first build does, with no end; `None` without a floor.
pub(crate) fn full_refresh_floor<'py>(model: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = model.py();
    let floor = config(model, CURSOR_START)?;
    if floor.is_none()
        || !config(model, "materialized")?.eq("incremental")?
        || config(model, "cursor")?.is_none()
        || config(model, "incremental_mode")?.eq("microbatch")?
    {
        return Ok(py.None().into_bound(py));
    }
    let cursor_type = config(model, "cursor_type")?;
    let kind = if cursor_type.is_truthy()? {
        cursor_type
    } else {
        string(py, "timestamp")
    };
    let sentinel = host_entry(py, ExecutorHost::BoundSentinel)?;
    new_record_with(
        py,
        RecordId::CursorBounds,
        &[
            ("start", parse_value(&floor, &kind)?),
            ("end", native_field(&sentinel, "END")?),
        ],
    )
}

/// One model's cursor bounds from its snapshot, overrides and cursor policies; `None` when unbounded by a full refresh.
pub(crate) fn compute_model_cursor_bounds<'py>(
    request: &ModelSqlRequest<'py>,
    context: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let model = request.model.clone();
    let py = model.py();
    if !config(&model, "materialized")?.eq("incremental")? || config(&model, "cursor")?.is_none() {
        return Ok(py.None().into_bound(py));
    }
    let incremental_mode = config(&model, "incremental_mode")?;
    let future_config = future_cursor_config(
        &model,
        &class_field(context, |c: &ModelPlanContext| &c.future_cursor_config)?,
    )?;
    let start_config = start_cursor_config(
        &model,
        &class_field(context, |c: &ModelPlanContext| &c.start_cursor_config)?,
    )?;
    if incremental_mode.eq("microbatch")? {
        return unbounded(py);
    }
    let cursor_type = config(&model, "cursor_type")?;
    let cursor_grain = config(&model, "cursor_grain")?;
    let (start_override, end_override) = request.cursor_overrides.clone();
    let bounded = object(
        py,
        resolve_bounded_cursor_override(
            &start_override,
            &end_override,
            &cursor_type,
            &cursor_grain,
        )?,
    )?;
    if !bounded.is_none() {
        return Ok(bounded);
    }
    let snapshot = &request.snapshot;
    let mut cursor_snapshot =
        native_field(snapshot, "cursor_snapshots")?.call_method1("get", (name_object(&model)?,))?;
    let roles = resolve_cursor_input_roles(&model)?;
    let producers = class_field(context, |c: &ModelPlanContext| {
        &c.runtime_cursor_producer_names
    })?;
    let mut runtime_owned = false;
    for name in native_field(&roles, "watermark_inputs")?.try_iter()? {
        if producers.contains(name?)? {
            runtime_owned = true;
            break;
        }
    }
    let full_refresh = request.full_refresh;
    let replaces = request.replaces_relation;
    if !full_refresh && !runtime_owned && !cursor_snapshot.is_none() {
        let empty = native_field(
            &cursor_inputs_without_rows(&cursor_snapshot)?,
            "input_names",
        )?;
        if empty.is_truthy()?
            && replaces
            && (destination_exists(&model, snapshot)?
                || history_redirected(&model, &cursor_snapshot)?)
        {
            let refusal = object(
                py,
                empty_input_rebuild_refusal(
                    &name_object(&model)?.extract::<String>()?,
                    empty.extract::<Vec<String>>()?,
                    cursor_type.extract::<Option<String>>()?.as_deref(),
                ),
            )?;
            return Err(PyErr::from_value(call_with(
                &error_class(py, ErrorId::PlannerInput)?,
                &[
                    ("message", refusal.get_item(0)?),
                    ("code", string(py, "S302")),
                    ("help", refusal.get_item(1)?),
                ],
            )?));
        }
        if empty.is_truthy()? {
            return empty_cursor_window(&cursor_type, &config(&model, "cursor_start")?);
        }
        if !native_field(&cursor_snapshot, "watermarks_available")?.is_truthy()? {
            let unreadable = native_field(&cursor_snapshot, "unreadable_input_names")?;
            let names = if unreadable.is_truthy()? {
                unreadable
            } else {
                native_field(&cursor_snapshot, "unavailable_watermark_tags")?
            };
            return Err(PyErr::from_value(unreadable_cursor_inputs_error(
                py,
                &name_object(&model)?.extract::<String>()?,
                cursor_type.extract::<Option<String>>()?.as_deref(),
                names.extract::<Vec<String>>()?,
            )?));
        }
    }
    if full_refresh {
        return Ok(py.None().into_bound(py));
    }
    if runtime_owned {
        return unbounded(py);
    }
    if cursor_snapshot.is_none() {
        return Ok(py.None().into_bound(py));
    }
    if replaces {
        cursor_snapshot = without_destination_cursor(&cursor_snapshot)?;
    }
    let backfill = &request.backfill;
    let duration = if native_field(backfill, "action")?.eq("bounded")? {
        native_field(backfill, "duration")?
    } else {
        py.None().into_bound(py)
    };
    let policy = new_record_with(
        py,
        RecordId::MaximumStartPolicyInputs,
        &[
            ("config", start_config),
            (
                "invocation_time",
                class_field(context, |c: &ModelPlanContext| &c.invocation_time)?,
            ),
            (
                "incremental_strategy",
                config(&model, "incremental_strategy")?,
            ),
            ("incremental_mode", incremental_mode),
        ],
    )?;
    let bounds = compute_cursor_bounds(
        (cursor_snapshot.clone(), policy),
        (&config(&model, "cursor_start")?, &cursor_grain),
        (&cursor_type, &config(&model, "lookback")?, &duration),
        (start_override.clone(), end_override.clone(), false),
    )?;
    if bounds.is_none() {
        return Ok(bounds);
    }
    resolve_future_cursor_safety(
        &bounds,
        (&cursor_type, &cursor_grain),
        (
            &future_config,
            &class_field(context, |c: &ModelPlanContext| &c.invocation_time)?,
        ),
        (
            &(!start_override.is_none() && !end_override.is_none())
                .into_pyobject(py)?
                .to_owned()
                .into_any(),
            &native_field(&cursor_snapshot, "input_evidence")?,
        ),
    )
}
