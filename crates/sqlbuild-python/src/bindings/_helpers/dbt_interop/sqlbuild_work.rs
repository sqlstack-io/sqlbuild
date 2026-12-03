//! Enforce interop plan safety before entering the Python build executor.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::types::PyDict;
use pyo3::{IntoPyObjectExt, pyfunction, wrap_pyfunction};
use sqlbuild_core::build_command::constants::{
    EXECUTION_LIMIT_DBT_NOTE, MISSING_ORIGIN_DBT_HELP, RETENTION_DECREASE_DBT_HELP,
    SNAPSHOT_FULL_REFRESH_DBT_HELP, TABLE_TYPE_DOWNGRADE_DBT_HELP,
};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_host::models::{BuildExecutionResult, BuildStatus};

use crate::bindings::_helpers::build_command::policies::enforce_plan_safety_policies_binding;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::build_command::main::boolean::boolean;
use sqlbuild_python_base::build_command::main::emit::emit;
use sqlbuild_python_base::build_command::main::joined::joined;
use sqlbuild_python_base::build_command::main::keyword_relay::keyword_relay;
use sqlbuild_python_base::build_command::main::none::none;
use sqlbuild_python_base::build_command::main::text::text;
use sqlbuild_python_base::build_command::main::tuple::tuple;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::types::ReadResult;
use sqlbuild_python_base::presentation_text::models::PythonCliStyle;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_outputs::main::write_runtime_target::write_runtime_target;
use sqlbuild_python_output::build_progress::main::batch_complete_callback::batch_complete_callback;
use sqlbuild_python_output::build_progress::main::build_result_text::build_result_text;
use sqlbuild_python_output::build_progress::main::format_build_footer_with::format_build_footer_with;
use sqlbuild_python_output::build_progress::main::format_execution_header::format_execution_header;
use sqlbuild_python_output::build_progress::models::BuildProgressCallbacks;
use sqlbuild_python_output::build_progress::models::ConnectionProgressReporter;

const WORK_OPTIONS: (&[&str], &[&str]) = (
    &[
        "context",
        "own_tables_location",
        "command",
        "project",
        "project_dir",
        "fail_fast",
        "verbose",
    ],
    &[],
);

/// Interop has no allow flags; destructive work uses the ordinary interactive safety gates.
#[pyfunction]
fn dbt_interop_plan_safety_gates(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    new_record_with(
        py,
        RecordId::PlanSafetyGates,
        &[
            ("allow_missing_migration_origin", boolean(py, false)),
            ("allow_snapshot_full_refresh", boolean(py, false)),
            ("allow_table_type_downgrade", boolean(py, false)),
            ("allow_retention_decrease", boolean(py, false)),
            (
                "missing_origin_help",
                MISSING_ORIGIN_DBT_HELP.into_bound_py_any(py)?,
            ),
            (
                "snapshot_full_refresh_help",
                SNAPSHOT_FULL_REFRESH_DBT_HELP.into_bound_py_any(py)?,
            ),
            (
                "table_type_downgrade_help",
                TABLE_TYPE_DOWNGRADE_DBT_HELP.into_bound_py_any(py)?,
            ),
            (
                "retention_decrease_help",
                RETENTION_DECREASE_DBT_HELP.into_bound_py_any(py)?,
            ),
            (
                "execution_limit_note",
                EXECUTION_LIMIT_DBT_NOTE.into_bound_py_any(py)?,
            ),
        ],
    )
}

/// Execute SQLBuild work only after its plan safety policies succeed.
#[pyfunction]
#[pyo3(signature = (**options))]
pub(crate) fn execute_dbt_sqlbuild_work<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<i64> {
    let args = KeywordArguments::read(py, "execute_dbt_sqlbuild_work", options, WORK_OPTIONS)?;
    let context = args.value("context")?;
    let project = args.value("project")?;
    let plan = native_field(&context, "plan_output")?;
    let output = native_field(&context, "output_stream")?;
    let color = native_field(&context, "use_color")?;
    enforce_plan_safety_policies_binding(
        py,
        Some(keywords(
            py,
            &[
                ("plan", plan.clone()),
                ("gates", dbt_interop_plan_safety_gates(py)?),
                (
                    "snapshots_config",
                    native_field(&context, "snapshots_config")?,
                ),
                (
                    "target_name",
                    native_field(&project, "effective_target_name")?,
                ),
                (
                    "execution_limits",
                    native_field(&context, "execution_limits")?,
                ),
                (
                    "streams",
                    tuple(py, &[py.import("sys")?.getattr("stdin")?, output.clone()])?,
                ),
            ],
        )?),
    )
    .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    let callbacks = BuildProgressCallbacks::new(
        py,
        Some(keywords(
            py,
            &[
                ("plan", plan.clone()),
                ("use_color", color.clone()),
                ("verbose", args.value("verbose")?),
                ("debug", boolean(py, false)),
            ],
        )?),
    )
    .and_then(|value| pyo3::Bound::new(py, value))
    .map(pyo3::Bound::into_any)?;
    let command = args.value("command")?;
    let kinds = record_class(py, RecordId::DbtInteropCommand)?;
    let display = if command.eq(native_field(&kinds, "RUN")?)? {
        "sqb build --no-tests --no-audits".to_owned()
    } else {
        format!(
            "sqb {}",
            native_field(&command, "value")?.extract::<String>()?
        )
    };
    let concurrency = native_field(&context, "concurrency")?;
    let header = pyo3::IntoPyObjectExt::into_bound_py_any(
        format_execution_header(
            &text(py, &display).extract::<String>()?,
            none(py).extract::<Option<String>>()?.as_deref(),
            concurrency.clone().extract::<i64>()?,
        ),
        py,
    )?;
    let style = Bound::new(py, PythonCliStyle::new(&color.clone())?).map(Bound::into_any)?;
    emit(
        &output,
        &format!(
            "{}  {}\n\n",
            style
                .call_method1("object_name", ("SQLBuild execution",))?
                .extract::<String>()?,
            style
                .call_method1("muted", (header,))?
                .extract::<String>()?
        ),
    )?;
    let connection = ConnectionProgressReporter::new(
        py,
        Some(keywords(
            py,
            &[
                ("adapter_name", native_field(&context, "adapter_name")?),
                ("stream", output.clone()),
                ("blank_line_after_complete", boolean(py, true)),
                ("use_color", color.clone()),
            ],
        )?),
    )
    .and_then(|value| pyo3::Bound::new(py, value))
    .map(pyo3::Bound::into_any)?;
    let build = command.eq(native_field(&kinds, "BUILD")?)?;
    let runtime = call_with(
        &host_entry(py, ExecutorHost::BuildRuntimeParams)?,
        &[
            ("run_id", native_field(&project, "run_id")?),
            ("run_tests", boolean(py, build)),
            ("run_audits", boolean(py, build)),
            ("own_tables_location", args.value("own_tables_location")?),
            ("fail_fast", args.value("fail_fast")?),
            ("max_concurrency", concurrency),
            ("use_color", color.clone()),
        ],
    )?;
    let hooks = call_with(
        &host_entry(py, ExecutorHost::BuildCallbacks)?,
        &[
            (
                "on_node_start",
                keyword_relay(
                    native_field(&callbacks, "on_node_start")?,
                    &["name", "resource_kind"],
                )?,
            ),
            (
                "on_node_complete",
                native_field(&callbacks, "on_node_complete")?,
            ),
            (
                "on_sub_progress",
                native_field(&callbacks, "on_sub_progress")?,
            ),
            ("on_batch_complete", batch_complete_callback(&callbacks)?),
            (
                "on_connection_start",
                native_field(&connection, "on_connection_start")?,
            ),
            (
                "on_connection_complete",
                keyword_relay(
                    native_field(&connection, "on_connection_complete")?,
                    &["connection_count", "elapsed_seconds"],
                )?,
            ),
            (
                "on_connection_error",
                keyword_relay(
                    native_field(&connection, "on_connection_error")?,
                    &["connection_count", "elapsed_seconds"],
                )?,
            ),
        ],
    )?;
    let ran = call_with(
        &host_entry(py, ExecutorHost::RunBuildPipeline)?,
        &[
            ("plan", plan.clone()),
            (
                "connection_config",
                native_field(&context, "connection_config")?,
            ),
            ("adapter", native_field(&context, "adapter")?),
            ("settings", native_field(&project, "settings")?),
            ("runtime", runtime),
            ("callbacks", hooks),
        ],
    );
    let closed = callbacks.cast::<BuildProgressCallbacks>()?.get().close(py);
    let result = ran?;
    closed?;
    let result = BuildExecutionResult::read(&result)?;
    write_runtime_target(
        &joined(&args.value("project_dir")?, &["target"])?,
        &plan,
        &result,
    )?;
    let footer = format_build_footer_with(
        &build_result_text(py, &result)?,
        (
            native_field(&callbacks, "elapsed")?.extract::<f64>()?,
            color.extract::<bool>()?,
        ),
        None,
        Vec::new(),
    )?;
    emit(&output, &format!("\n{footer}\n"))?;
    Ok(i64::from(result.status != BuildStatus::Success))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(dbt_interop_plan_safety_gates, module)?)?;
    module.add_function(wrap_pyfunction!(execute_dbt_sqlbuild_work, module)?)
}
