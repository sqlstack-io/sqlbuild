//! `sqb debug`: report the runtime, resolved configuration and connection health.

use sqlbuild_python_base::python_entry;
use sqlbuild_python_front::contracts::models::ConnectionRole;
use std::path::PathBuf;

use dagnet_project::debug_report::main::debug_provider_lines::debug_provider_lines;
use dagnet_project::debug_report::main::debug_runtime_lines::debug_runtime_lines;
use dagnet_project::debug_report::main::write_report_file::write_report_file;
use dagnet_project::debug_report::models::{DebugConfigFiles, DebugProvider, DebugRuntime};
use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyModule, PyResult, Python};
use pyo3::types::{PyBool, PyDict, PyDictMethods, PyFloat, PyInt, PyString, PyTuple};
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_core::debug_report::main::debug_config_files::debug_config_files;
use sqlbuild_core::debug_report::main::debug_configuration_lines::debug_configuration_lines;
use sqlbuild_core::debug_report::main::debug_connection_lines::debug_connection_lines;
use sqlbuild_core::debug_report::main::debug_failure::debug_failure;
use sqlbuild_core::debug_report::main::format_debug_json::format_debug_json;
use sqlbuild_core::debug_report::main::format_debug_text::format_debug_text;
use sqlbuild_core::debug_report::models::{
    ConnectionCheck, ConnectionValue, DebugProjectFacts, DebugReport, WarehouseCheck,
};
use sqlbuild_orchestration::dev_events::constants::DEBUG_REPORT_VARIABLE;

use crate::bindings::_helpers::cli::failure_cause::FailureCause;
use crate::bindings::_helpers::cli::failure_cause::report_failure_cause;
use crate::bindings::_helpers::command_runtime::connection::local_database_files;
use crate::bindings::_helpers::command_runtime::connection::project_connection_config;
use crate::bindings::_helpers::command_runtime::runtime_errors::expected_resolution_error;
use crate::bindings::_helpers::command_runtime::runtime_errors::resolution_message;
use crate::bindings::_helpers::command_runtime::warehouse_scope::command_warehouse_scope;
use crate::bindings::_helpers::command_runtime::warehouses::CommandScope;
use crate::bindings::_helpers::command_runtime::warehouses::WarehouseInputs;
use crate::bindings::_helpers::command_runtime::warehouses::apply_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::command_scope;
use crate::bindings::_helpers::command_runtime::warehouses::effective_warehouses;
use crate::bindings::_helpers::command_runtime::warehouses::find_authored;
use crate::bindings::_helpers::command_runtime::warehouses::resolve_job_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::resolve_warehouse;
use crate::bindings::_helpers::command_runtime::warehouses::selected_target_name;
use crate::bindings::_helpers::native_host::warehouse_metadata::history_reads_wake_compute;
use dagnet_python::bindings::models::KeywordArguments;
use serde_json::Value;
use sqlbuild_analysis::job_settings::constants::WAREHOUSE_SETTING;
use sqlbuild_config::command_connection::constants::RELATIVE_FILE_ROOT_KEY;
use sqlbuild_core::process_environment::main::env_file_marker::env_file_marker;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::command_runtime::main::resolve_cli_adapter::resolve_cli_adapter;
use sqlbuild_python_base::native_host::main::redirect_stdout_to_stderr::redirect_stdout_to_stderr;
use sqlbuild_python_base::orchestration_reads::main::missing_secrets::missing_secrets;
use sqlbuild_python_base::orchestration_reads::main::secret_variables::secret_variables;
use sqlbuild_python_base::presentation_text::main::stdout_supports_color::stdout_supports_color;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_attachment::main::effective_target_namespace::effective_target_namespace;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::discovery::main::project::discover_configured_providers::discover_configured_providers;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use sqlbuild_python_front::discovery::models::SecretPolicy;

const SQLSERVER_ADAPTER: &str = "sqlserver";
const DEBUG_OPTIONS: (&[&str], &[&str]) = (
    &[],
    &[
        "project_dir",
        "no_color",
        "no_connection",
        "selected_target",
        "json_output",
        "verbose",
    ],
);

/// The Python objects and options one debug invocation resolves against.
struct DebugContext<'py> {
    project_dir: Bound<'py, PyAny>,
    discovered_inputs: Bound<'py, PyAny>,
    selected_target: Bound<'py, PyAny>,
    adapter: Bound<'py, PyAny>,
}

fn runtime(py: Python<'_>) -> PyResult<DebugRuntime> {
    let platform: Bound<'_, PyModule> = py.import("platform")?;
    let sqlbuild_version: Option<String> =
        match imported(py, "importlib.metadata", "version")?.call1(("sqlbuild",)) {
            Ok(version) => Some(version.str()?.extract()?),
            Err(error)
                if error.is_instance(
                    py,
                    &imported(py, "importlib.metadata", "PackageNotFoundError")?,
                ) =>
            {
                None
            }
            Err(error) => return Err(error),
        };
    Ok(DebugRuntime {
        version: sqlbuild_version,
        python_version: platform.call_method0("python_version")?.str()?.extract()?,
        python_path: py.import("sys")?.getattr("executable")?.str()?.extract()?,
        os_info: platform.call_method0("platform")?.str()?.extract()?,
    })
}

/// A non-empty string value, as `_display_target_value` accepts it.
fn target_value(value: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if !value.is_instance_of::<PyString>() {
        return Ok(None);
    }
    let text: String = value.extract()?;
    Ok((!text.is_empty()).then_some(text))
}

/// `str(path)` of a joined path, normalised as `pathlib` normalises it.
fn path_text(py: Python<'_>, path: &PathBuf) -> PyResult<String> {
    imported(py, "pathlib", "Path")?
        .call1((path,))?
        .str()?
        .extract()
}

fn optional_string(value: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if value.is_none() {
        return Ok(None);
    }
    Ok(Some(value.str()?.extract()?))
}

fn warehouse_checks(
    context: &DebugContext<'_>,
    (command_scope, base_connection): (&CommandScope<'_>, &Bound<'_, PyAny>),
) -> PyResult<Vec<WarehouseCheck>> {
    let py: Python<'_> = context.adapter.py();
    let supports_session_warehouse: bool =
        native_field(&context.adapter, "supports_session_warehouse")?.is_truthy()?;
    let adapter_name: String = native_field(&context.adapter, "adapter_name")?
        .str()?
        .extract()?;
    let inputs: WarehouseInputs<'_, '_> = WarehouseInputs {
        discovered_inputs: &context.discovered_inputs,
        selected_target: &context.selected_target,
    };
    let environment: Vec<(String, Vec<String>)> =
        match (supports_session_warehouse, &command_scope.cli_warehouse) {
            (true, None) => match effective_warehouses(inputs, base_connection) {
                Ok(warehouses) => warehouses
                    .into_iter()
                    .map(|warehouse| (warehouse.group, warehouse.environment))
                    .collect(),
                Err(error) if expected_resolution_error(py, &error)? => Vec::new(),
                Err(error) => return Err(error),
            },
            _ => Vec::new(),
        };
    let from_environment = |group: &str, source: String| -> String {
        match environment.iter().find(|(name, _)| name == group) {
            Some((_, names)) if !names.is_empty() => {
                let names: Vec<String> = names.iter().map(|name| format!("${name}")).collect();
                format!("{source}, from {}", names.join(", "))
            }
            _ => source,
        }
    };
    let mut checks: Vec<WarehouseCheck> = Vec::new();
    for group in record_class(py, RecordId::WarehouseGroup)?.try_iter()? {
        let group: Bound<'_, PyAny> = group?;
        let group_name: String = native_field(&group, "value")?.str()?.extract()?;
        if !supports_session_warehouse {
            if let Some(found) = find_authored(inputs, &group)? {
                checks.push(WarehouseCheck::NotUsed {
                    group: group_name,
                    adapter_name: adapter_name.clone(),
                    source: found.source(),
                });
            }
            continue;
        }
        let resolved: PyResult<(Option<String>, String)> = resolve_warehouse(
            Some(inputs),
            (&group, command_scope.cli_warehouse.as_deref()),
            (base_connection, &command_scope.cli_vars),
        );
        checks.push(match resolved {
            Ok((warehouse, source)) => WarehouseCheck::Resolved {
                source: from_environment(&group_name, source),
                group: group_name,
                warehouse: warehouse.filter(|warehouse| !warehouse.is_empty()),
            },
            Err(error) if expected_resolution_error(py, &error)? => WarehouseCheck::Unresolved {
                group: group_name,
                error: resolution_message(py, &error)?,
            },
            Err(error) => return Err(error),
        });
    }
    if command_scope.cli_warehouse.is_none() {
        let unsupported: Option<&str> = (!supports_session_warehouse).then_some(&adapter_name);
        checks.extend(job_warehouse_checks(
            inputs,
            &command_scope.cli_vars,
            unsupported,
        )?);
    }
    Ok(checks)
}

/// Each job with a `warehouse` that may run on the selected target: the warehouse its name means there, or not applied when the adapter (`unsupported`) has none.
fn job_warehouse_checks(
    inputs: WarehouseInputs<'_, '_>,
    cli_vars: &Bound<'_, PyAny>,
    unsupported: Option<&str>,
) -> PyResult<Vec<WarehouseCheck>> {
    let py: Python<'_> = inputs.discovered_inputs.py();
    let project_dir: Bound<'_, PyAny> = native_field(inputs.discovered_inputs, "project_dir")?;
    if project_dir.is_none() {
        return Ok(Vec::new());
    }
    let target_name: Option<String> = selected_target_name(inputs)?;
    let mut checks: Vec<WarehouseCheck> = Vec::new();
    for (_, job) in &orchestration_declarations(&project_dir)?.jobs {
        let Some(Value::String(name)) = job.settings.get(WAREHOUSE_SETTING) else {
            continue;
        };
        let runs_here: bool = job.run.targets.is_empty()
            || target_name
                .as_ref()
                .is_some_and(|target| job.run.targets.contains(target));
        if !runs_here {
            continue;
        }
        let job_name: &str = &job.run.name.value;
        let group: String = format!("job {job_name}");
        checks.push(match unsupported {
            Some(adapter_name) => WarehouseCheck::NotApplied {
                group,
                adapter_name: adapter_name.to_owned(),
                source: format!("job {job_name} warehouse = \"{name}\""),
            },
            None => match resolve_job_warehouse(inputs, (job_name, name), cli_vars) {
                Ok(Ok((warehouse, source))) => WarehouseCheck::Resolved {
                    group,
                    warehouse: Some(warehouse),
                    source,
                },
                Ok(Err(error)) => WarehouseCheck::Unresolved {
                    group,
                    error: error.message().to_owned(),
                },
                Err(error) if expected_resolution_error(py, &error)? => {
                    WarehouseCheck::Unresolved {
                        group,
                        error: resolution_message(py, &error)?,
                    }
                }
                Err(error) => return Err(error),
            },
        });
    }
    Ok(checks)
}

fn providers(discovered_inputs: &Bound<'_, PyAny>) -> PyResult<Vec<DebugProvider>> {
    let from_env_file: Vec<String> = env_file_marker()
        .map(|marker| marker.names)
        .unwrap_or_default();
    let mut providers: Vec<DebugProvider> = Vec::new();
    for provider in native_field(discovered_inputs, "providers")?.try_iter()? {
        let provider: Bound<'_, PyAny> = provider?;
        let provider_class: Bound<'_, PyAny> = native_field(&provider, "provider_class")?;
        let missing: Vec<String> = missing_secrets(&provider_class)?;
        let secrets: Vec<(String, bool)> = secret_variables(&provider_class)?
            .into_iter()
            .map(|variable| {
                let set: bool = !missing.contains(&variable);
                (variable, set)
            })
            .collect();
        providers.push(DebugProvider {
            from_env_file: secrets
                .iter()
                .filter(|(variable, set)| *set && from_env_file.contains(variable))
                .map(|(variable, _)| variable.clone())
                .collect(),
            secrets,
            name: native_field(&provider, "name")?.str()?.extract()?,
            relative_path: native_field(&provider, "relative_path")?.str()?.extract()?,
            class_name: native_field(&provider, "provider_class")?
                .getattr("__name__")?
                .str()?
                .extract()?,
        });
    }
    Ok(providers)
}

fn connection_settings(config: &Bound<'_, PyDict>) -> PyResult<Vec<(String, ConnectionValue)>> {
    let mut settings: Vec<(String, ConnectionValue)> = Vec::new();
    for (key, value) in config.iter() {
        let shown: ConnectionValue = if value.is_none() {
            ConnectionValue::Null
        } else if value.is_instance_of::<PyBool>()
            || value.is_instance_of::<PyInt>()
            || value.is_instance_of::<PyFloat>()
        {
            ConnectionValue::Scalar(value.str()?.extract()?)
        } else {
            ConnectionValue::Text(value.str()?.extract()?)
        };
        settings.push((key.extract()?, shown));
    }
    Ok(settings)
}

/// The message of an ordinary exception; anything else, such as an interrupt, propagates.
fn check_failure(py: Python<'_>, error: PyErr) -> PyResult<String> {
    if !error.is_instance_of::<PyException>(py) {
        return Err(error);
    }
    error.value(py).str()?.extract()
}

fn connection_check(
    adapter: &Bound<'_, PyAny>,
    connection_config: &Bound<'_, PyDict>,
) -> PyResult<ConnectionCheck> {
    let py: Python<'_> = adapter.py();
    let connection: Bound<'_, PyAny> = match adapter.call_method1("connect", (connection_config,)) {
        Ok(connection) => connection,
        Err(error) => return Ok(ConnectionCheck::ConnectFailed(check_failure(py, error)?)),
    };
    let queried: PyResult<Bound<'_, PyAny>> = call_with(
        &native_field(adapter, "query")?,
        &[
            ("connection", connection.clone()),
            ("sql", PyString::new(py, "SELECT 1").into_any()),
            ("limit", py.None().into_bound(py)),
        ],
    );
    let query_error: Option<String> = match queried {
        Ok(_) => None,
        Err(error) if error.is_instance_of::<PyException>(py) => {
            adapter.call_method1("close", (&connection,))?;
            Some(error.value(py).str()?.extract()?)
        }
        Err(error) => {
            adapter.call_method1("close", (&connection,))?;
            return Err(error);
        }
    };
    if query_error.is_none() {
        adapter.call_method1("close", (&connection,))?;
    }
    Ok(ConnectionCheck::Connected { query_error })
}

/// The effective connection: the base connection with the command's warehouse applied.
fn effective_connection<'py>(
    context: &DebugContext<'py>,
    (adapter_name, base_connection): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = adapter_name.py();
    let applied: PyResult<Bound<'py, PyAny>> = apply_warehouse(
        base_connection,
        (adapter_name, &context.project_dir),
        Some(WarehouseInputs {
            discovered_inputs: &context.discovered_inputs,
            selected_target: &context.selected_target,
        }),
    );
    match applied {
        Err(error) if expected_resolution_error(py, &error)? => Ok(base_connection.clone()),
        applied => applied,
    }
}

fn build_report(
    py: Python<'_>,
    project_dir: &PathBuf,
    (selected_target, check_connection, verbose): (Bound<'_, PyAny>, bool, bool),
) -> PyResult<DebugReport> {
    let project_dir_object: Bound<'_, PyAny> =
        imported(py, "pathlib", "Path")?.call1((project_dir,))?;
    let discovered_inputs: Bound<'_, PyAny> =
        discover_configured_providers(py, &project_dir_object, SecretPolicy::Defer)?;
    let files: DebugConfigFiles = debug_config_files(project_dir);
    let adapter_name: Bound<'_, PyAny> = resolve_effective_adapter_name(
        &native_field(&discovered_inputs, "project_config")?,
        &native_field(&discovered_inputs, "local_config")?,
    )?;
    let adapter: Bound<'_, PyAny> = resolve_cli_adapter(&adapter_name, &project_dir_object)?;
    let context: DebugContext<'_> = DebugContext {
        project_dir: project_dir_object,
        discovered_inputs,
        selected_target,
        adapter,
    };
    let command_scope: CommandScope<'_> = command_scope(py)?;
    let none: Bound<'_, PyAny> = py.None().into_bound(py);
    let unscoped: Bound<'_, PyAny> =
        Bound::new(py, command_warehouse_scope(&none, &none, None)?)?.into_any();
    let base_connection: Bound<'_, PyAny> = within(&unscoped, |_| {
        project_connection_config(
            &context.discovered_inputs,
            (&context.project_dir, &context.selected_target),
            (&py.None().into_bound(py), true),
            ConnectionRole::Writer,
        )
    })?;
    let connection_config: Bound<'_, PyDict> =
        effective_connection(&context, (&adapter_name, &base_connection))?.cast_into()?;
    let adapter_text: String = adapter_name.str()?.extract()?;
    let displayed_config: Bound<'_, PyDict> = connection_config.copy()?;
    if displayed_config.contains(RELATIVE_FILE_ROOT_KEY)? {
        displayed_config.del_item(RELATIVE_FILE_ROOT_KEY)?;
    }
    if adapter_text == SQLSERVER_ADAPTER {
        displayed_config.set_default("encrypt", true)?;
        displayed_config.set_default("trust_server_certificate", false)?;
    }
    let namespace: Bound<'_, PyTuple> = effective_target_namespace(
        (&context.discovered_inputs, &context.selected_target),
        (&adapter_text, connection_config.as_any(), &context.adapter),
    )?;
    let target_config: Bound<'_, PyAny> = namespace.get_item(1)?;
    let connection_name: Option<String> = if target_config.is_none() {
        None
    } else {
        optional_string(&native_field(&target_config, "connection_name")?)?
    };
    let facts: DebugProjectFacts = DebugProjectFacts {
        project_file: path_text(py, &files.project_file)?,
        local_file: files
            .local_file
            .as_ref()
            .map(|path| path_text(py, path))
            .transpose()?,
        project_name: native_field(&context.discovered_inputs, "project_config")?
            .getattr("name")?
            .str()?
            .extract()?,
        adapter_name: adapter_text,
        target_name: optional_string(&namespace.get_item(0)?)?.filter(|name| !name.is_empty()),
        connection_name,
        database: target_value(&namespace.get_item(2)?)?,
        schema: target_value(&namespace.get_item(3)?)?,
        env_file: env_file_marker(),
    };
    let warehouses: Vec<WarehouseCheck> =
        warehouse_checks(&context, (&command_scope, &base_connection))?;
    let providers: Vec<DebugProvider> = providers(&context.discovered_inputs)?;
    let check: ConnectionCheck = if check_connection {
        connection_check(&context.adapter, &connection_config)?
    } else {
        ConnectionCheck::Skipped
    };
    Ok(DebugReport {
        local_files: local_database_files(&context.adapter, &connection_config)?,
        history_reads_wake_compute: history_reads_wake_compute(&context.adapter)?,
        runtime: debug_runtime_lines(&runtime(py)?, "sqlbuild version"),
        configuration: debug_configuration_lines(&facts, &warehouses),
        missing_secrets: providers
            .iter()
            .flat_map(|provider| &provider.secrets)
            .filter(|(_, set)| !set)
            .count(),
        providers: debug_provider_lines(&providers, verbose, "sqb"),
        connection: debug_connection_lines(&connection_settings(&displayed_config)?, &check),
    })
}

/// `sqb debug`: validate project config and the active connection; `1` when a check failed.
#[python_entry("run_debug_command", signature = (**options))]
pub(crate) fn run_debug_command(
    py: Python<'_>,
    options: Option<Bound<'_, PyDict>>,
) -> PyResult<i32> {
    let arguments: KeywordArguments<'_> =
        KeywordArguments::read(py, "run_debug_command", options, DEBUG_OPTIONS)?;
    debug_command(
        &arguments.value("project_dir")?,
        &arguments.value("selected_target")?,
        DebugFlags {
            no_color: arguments.flag("no_color")?,
            no_connection: arguments.flag("no_connection")?,
            json_output: arguments.flag("json_output")?,
            verbose: arguments.passed("verbose")? && arguments.flag("verbose")?,
        },
    )
}

/// The switches of one `sqb debug` run.
pub(crate) struct DebugFlags {
    pub(crate) no_color: bool,
    pub(crate) no_connection: bool,
    pub(crate) json_output: bool,
    pub(crate) verbose: bool,
}

/// Validate project config and the active connection; `1` when a check failed.
pub(crate) fn debug_command(
    project_dir: &Bound<'_, PyAny>,
    selected_target: &Bound<'_, PyAny>,
    flags: DebugFlags,
) -> PyResult<i32> {
    let py: Python<'_> = project_dir.py();
    let project_dir: PathBuf = if project_dir.is_none() {
        imported(py, "pathlib", "Path")?
            .call_method0("cwd")?
            .extract()?
    } else {
        project_dir.extract()?
    };
    let json_output: bool = flags.json_output;
    let build = || {
        build_report(
            py,
            &project_dir,
            (selected_target.clone(), !flags.no_connection, flags.verbose),
        )
    };
    let report: DebugReport = if json_output {
        within(&redirect_stdout_to_stderr(py)?, |_| build())?
    } else {
        build()?
    };
    let text: String = if json_output {
        format_debug_json(&report) + "\n"
    } else {
        let use_color: bool = !flags.no_color && stdout_supports_color(py)?;
        format_debug_text(&report, CliStyle { use_color })
    };
    match std::env::var_os(DEBUG_REPORT_VARIABLE).filter(|_| json_output) {
        Some(report_file) => write_report_file(report_file.as_ref(), &text)?,
        None => {
            let stdout: Bound<'_, PyAny> = py.import("sys")?.getattr("stdout")?;
            stdout.call_method1("write", (text,))?;
            stdout.call_method0("flush")?;
        }
    }
    if let Some(failure) = debug_failure(&report) {
        report_failure_cause(FailureCause {
            error_type: failure.error_type,
            error_code: failure.error_code,
            message: failure.message,
            help: None,
        });
    }
    Ok(if report.success() { 0 } else { 1 })
}
