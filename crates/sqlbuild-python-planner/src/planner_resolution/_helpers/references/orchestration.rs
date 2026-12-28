//! Model, function and SQL-hook orchestration through adapter-owned rendering.

use crate::planner_phases::constants::UNBOUNDED_CURSOR_MARK;
use crate::planner_resolution::_helpers::cursor::cursor_model::{
    compute_model_cursor_bounds, unbounded,
};
use crate::planner_resolution::_helpers::cursor::cursor_ranges::model_cursor_snapshot;
use crate::planner_resolution::_helpers::references::values::text_literal;
use crate::planner_resolution::constants::{BOUNDED_BACKFILL, CURSOR_START};
use crate::planner_resolution::main::references::model_hook_entries::model_hook_entries;
use crate::planner_resolution::models::Resolution;
use crate::planner_resolution::models::{CursorFiltering, ModelSqlRequest};
use dagnet_python::bindings::models::KeywordArguments;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyString, PyTuple};
use pyo3::{PyErr, pyfunction};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_model_config::config_values::models::ConfigNode;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_front::attachments::main::resolve_cursor_intrinsics::resolve_cursor_intrinsics;
use sqlbuild_python_front::cursor::main::scalars::compare_values::compare_values;
use sqlbuild_python_front::cursor::main::scalars::render_value::render_value;
use sqlbuild_python_front::cursor::main::scalars::sentinel_to_token::sentinel_to_token;
use sqlbuild_python_front::cursor::main::scalars::try_parse::try_parse;
use sqlbuild_python_front::model_config::main::config::config_cursor_bound::config_cursor_bound;
use sqlbuild_python_front::model_config::main::config::config_node_of::config_node_of;
use sqlbuild_python_front::model_config::main::config::config_text_is::config_text_is;
use sqlbuild_python_front::model_config::main::config::config_text_object::config_text_object;
use sqlbuild_python_front::model_config::main::config::model_values::model_values;
use sqlbuild_python_project::compile_attachment::main::resolve_cursor_input_roles::resolve_cursor_input_roles;
use sqlbuild_python_project::compiled_views::main::compiled_models::model_name::model_name;
use sqlbuild_python_project::compiled_views::main::compiled_models::query_sql::query_sql;

const APPEND_STRATEGY: &str = "append";

#[pyfunction(name = "resolve_model_sql")]
#[pyo3(signature = (**kwargs))]
pub(crate) fn resolve_model_sql_of<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = KeywordArguments::read(
        py,
        "resolve_model_sql",
        kwargs,
        (
            &[
                "dialect",
                "model",
                "snapshot",
                "context",
                "backfill",
                "full_refresh",
                "cursor_overrides",
            ],
            &[
                "external_sql_reference_resolver",
                "replaces_relation",
                "full_rebuild_cause",
            ],
        ),
    )?;
    let context = args.value("context")?;
    let resolution = Resolution::of_context(
        Dialect::passed(args.value("dialect")?)?,
        &context,
        args.value("external_sql_reference_resolver")?,
    )?;
    let overrides = args.value("cursor_overrides")?;
    let cause = args.value("full_rebuild_cause")?;
    let request = ModelSqlRequest {
        model: args.value("model")?,
        snapshot: args.value("snapshot")?,
        backfill: args.value("backfill")?,
        full_refresh: args.flag("full_refresh")?,
        cursor_overrides: (
            native_field(&overrides, "start_cursor_override")?,
            native_field(&overrides, "end_cursor_override")?,
        ),
        replaces_relation: args.flag("replaces_relation")?,
        full_rebuild_cause: if cause.is_truthy()? {
            Some(cause.extract()?)
        } else {
            None
        },
    };
    let sql: String = resolve_model_sql(&resolution, &context, &request)?;
    Ok(PyString::new(py, &sql).into_any())
}

/// One model's planned SQL: references resolved, cursor inputs filtered and intrinsics bound.
pub(crate) fn resolve_model_sql<'py>(
    resolution: &Resolution<'py>,
    context: &Bound<'py, PyAny>,
    request: &ModelSqlRequest<'py>,
) -> PyResult<String> {
    let model = &request.model;
    let py = model.py();
    let cursor_type = config_text_object(py, &model_values(model)?, "cursor_type")?
        .unwrap_or_else(|| py.None().into_bound(py));
    let bounds = compute_model_cursor_bounds(request, context)?;
    let roles = resolve_cursor_input_roles(model)?;
    let whole_table = builds_whole_table(request)?;
    let filtering = CursorFiltering {
        bounds: bounds.clone(),
        filter_inputs: native_field(&roles, "filter_inputs")?,
        cursor_type: cursor_type.clone(),
        cursor_format: config_text_object(py, &model_values(model)?, "cursor_format")?
            .map(|value| value.extract())
            .transpose()?,
        lower_bound_inclusive: append_cursor_inclusive(model)?
            || !starts_at_target_watermark(request, &bounds, &cursor_type)?,
        keep_null_cursor: whole_table && !keyless_delete_insert(model)?,
    };
    let mut sql = resolution.resolve(&query_sql(model)?.extract::<String>()?, &filtering)?;
    let (_, uses_intrinsics) = resolve_cursor_intrinsics(py, &sql, None, None)?;
    let name: String = model_name(model)?;
    if uses_intrinsics {
        let cause = match &request.full_rebuild_cause {
            Some(cause) => Some(cause.clone()),
            None if request.full_refresh => Some("--full-refresh".to_owned()),
            None => None,
        };
        let bounds = match bounds {
            bounds if !bounds.is_none() => bounds,
            _ if cause.is_none()
                && native_field(&request.snapshot, "cursor_inputs_at_run")?.is_truthy()?
                && native_field(&roles, "watermark_inputs")?.is_truthy()? =>
            {
                unbounded(py)?
            }
            _ if cause.is_some() => {
                let (start, end) = full_build_range(model, &filtering, &resolution.dialect)?;
                sql = resolve_cursor_intrinsics(py, &sql, Some(&start), Some(&end))?.0;
                resolution.assert_resolved(&sql, &format!("Model '{name}'"))?;
                return Ok(sql);
            }
            _ => return Err(unresolved_bounds_error(py, &name)?),
        };
        sql = intrinsic_bounds(
            &sql,
            (whole_table.then_some(model), &bounds),
            &filtering,
            &resolution.dialect,
        )?;
    }
    resolution.assert_resolved(&sql, &format!("Model '{name}'"))?;
    Ok(sql)
}

/// Effective append cursor lower-bound inclusivity, applied when the window starts at the target's watermark.
fn append_cursor_inclusive(model: &Bound<'_, PyAny>) -> PyResult<bool> {
    let values = model_values(model)?;
    let py: Python<'_> = model.py();
    let append: bool = config_text_is(py, &values, "incremental_strategy", APPEND_STRATEGY)?;
    let inclusive: bool = match *config_node_of(&values, "append_cursor_inclusive")? {
        ConfigNode::Bool(flag) => flag,
        _ => true,
    };
    Ok(!append || inclusive)
}

/// Whether the cursor window starts at rows the target already holds: not when the build replaces the relation, the snapshot shows no target watermark, or the window starts above it, as when `cursor_start` rises past the table's last row. A window the run resolves starts at the higher of the two, so its floor decides.
fn starts_at_target_watermark<'py>(
    request: &ModelSqlRequest<'py>,
    bounds: &Bound<'py, PyAny>,
    cursor_type: &Bound<'py, PyAny>,
) -> PyResult<bool> {
    if request.replaces_relation {
        return Ok(false);
    }
    let cursor_snapshot = model_cursor_snapshot(&request.model, &request.snapshot)?;
    if cursor_snapshot.is_none() {
        return Ok(true);
    }
    let target_max = native_field(&cursor_snapshot, "target_max")?;
    if target_max.is_none() {
        return Ok(false);
    }
    let py = target_max.py();
    let planned = if bounds.is_none() {
        None
    } else {
        Some(native_field(bounds, "start")?)
    };
    let start = match planned {
        Some(start) if !start.is_instance(&host_entry(py, ExecutorHost::BoundSentinel)?)? => {
            Some(start)
        }
        _ => match config_cursor_bound(py, &model_values(&request.model)?, CURSOR_START)? {
            Some(floor) => try_parse(&floor, cursor_type)?,
            None => None,
        },
    };
    match start {
        Some(start) => Ok(compare_values(&start, &target_max)? <= 0),
        None => Ok(true),
    }
}

/// Whether the build creates the model's table from all its input; microbatch builds split rows into batches, and an explicit cursor window or bounded backfill loads only its window.
fn builds_whole_table(request: &ModelSqlRequest<'_>) -> PyResult<bool> {
    let model = &request.model;
    let (start_override, end_override) = &request.cursor_overrides;
    if !request.replaces_relation
        || !start_override.is_none()
        || !end_override.is_none()
        || native_field(&request.backfill, "action")?.eq(BOUNDED_BACKFILL)?
    {
        return Ok(false);
    }
    config_text_is(
        model.py(),
        &model_values(model)?,
        "incremental_mode",
        "microbatch",
    )
    .map(|microbatch| !microbatch)
}

/// Whether the model is a keyless delete_insert, which replaces rows by window and so refuses rows without a cursor.
fn keyless_delete_insert(model: &Bound<'_, PyAny>) -> PyResult<bool> {
    let values = model_values(model)?;
    Ok(
        config_text_is(model.py(), &values, "incremental_strategy", "delete_insert")?
            && !has_key(&*config_node_of(&values, "unique_key")?)
            && !has_key(&*config_node_of(&values, "replace_key")?),
    )
}

/// Whether a key setting names at least one column.
fn has_key<H>(node: &ConfigNode<H>) -> bool {
    match node {
        ConfigNode::Str(column) => !column.is_empty(),
        ConfigNode::List(columns) | ConfigNode::Tuple(columns) => !columns.is_empty(),
        _ => false,
    }
}

/// `__cursor_start()` / `__cursor_end()` as typed literals; given the model of a whole-table build, the start is a full build's.
fn intrinsic_bounds<'py>(
    sql: &str,
    (whole_table_model, bounds): (Option<&Bound<'py, PyAny>>, &Bound<'py, PyAny>),
    filtering: &CursorFiltering<'py>,
    dialect: &Bound<'py, Dialect>,
) -> PyResult<String> {
    let py = dialect.py();
    let literal = |field: &str| -> PyResult<String> {
        let token = sentinel_to_token(&native_field(bounds, field)?)?;
        if let Some(format) = &filtering.cursor_format {
            return text_literal(&token, format);
        }
        call_with(
            &dialect.syntax("render_cursor_bound_literal")?,
            &[
                ("value", PyString::new(py, &token).into_any()),
                ("cursor_type", filtering.cursor_type.clone()),
            ],
        )?
        .extract()
    };
    let start_sql = match whole_table_model {
        Some(model) => full_build_range(model, filtering, dialect)?.0,
        None => literal("start")?,
    };
    let end_sql = literal("end")?;
    Ok(resolve_cursor_intrinsics(py, sql, Some(&start_sql), Some(&end_sql))?.0)
}

fn unresolved_bounds_error(py: Python<'_>, name: &str) -> PyResult<PyErr> {
    let error = error_class(py, ErrorId::PlannerInput)?;
    let message =
        format!("Model '{name}' uses cursor intrinsics, but cursor bounds could not be resolved");
    Ok(PyErr::from_value(error.call1((message,))?))
}

/// A non-microbatch full build's intrinsic bounds: the model's `cursor_start` floor or the cursor type's lowest value, to its highest.
fn full_build_range<'py>(
    model: &Bound<'py, PyAny>,
    filtering: &CursorFiltering<'py>,
    dialect: &Bound<'py, Dialect>,
) -> PyResult<(String, String)> {
    let py = model.py();
    let cursor_type = &filtering.cursor_type;
    let (lowest, highest): (String, String) = call_with(
        &dialect.syntax("cursor_type_range")?,
        &[("cursor_type", cursor_type.clone())],
    )?
    .extract()?;
    let literal = |value: &str| -> PyResult<String> {
        if let Some(format) = &filtering.cursor_format {
            return text_literal(value, format);
        }
        call_with(
            &dialect.syntax("render_cursor_bound_literal")?,
            &[
                ("value", PyString::new(py, value).into_any()),
                ("cursor_type", cursor_type.clone()),
            ],
        )?
        .extract()
    };
    let floor = match config_cursor_bound(py, &model_values(model)?, CURSOR_START)? {
        Some(floor) => try_parse(&floor, cursor_type)?,
        None => None,
    };
    let start = match floor {
        Some(floor) => literal(&render_value(&floor)?)?,
        None if filtering.cursor_format.is_some() => format!("'0000' {UNBOUNDED_CURSOR_MARK}"),
        None => format!("{} {UNBOUNDED_CURSOR_MARK}", literal(&lowest)?),
    };
    let ceiling = if filtering.cursor_format.is_some() {
        "'999999999999999'".to_owned()
    } else {
        literal(&highest)?
    };
    Ok((start, format!("{ceiling} {UNBOUNDED_CURSOR_MARK}")))
}

#[pyfunction]
#[pyo3(signature = (*, model, dialect, context, external_sql_reference_resolver))]
pub(crate) fn resolve_model_hook_entries<'py>(
    model: &Bound<'py, PyAny>,
    dialect: Bound<'py, Dialect>,
    context: Bound<'py, PyAny>,
    external_sql_reference_resolver: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let resolution = Resolution::of_context(dialect, &context, external_sql_reference_resolver)?;
    model_hook_entries(model, &resolution)
}
