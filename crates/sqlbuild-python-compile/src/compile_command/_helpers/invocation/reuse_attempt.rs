//! Check whether a compile can replay the stored result, replay it on a hit and leave a launch record.

use crate::compile_command::_helpers::invocation::full_compile_notice::{
    Undecided, announce, defer, edited_files,
};
use crate::compile_command::main::invocation::reuse_debug::reuse_debug;
use crate::compile_outputs::models::NativeReuseAttempt;
use sqlbuild_cache::project_reuse::models::DeltaCandidate;
use sqlbuild_core::full_compile::constants::{
    DEBUG, EDIT_COMPILE_FAILED, EDIT_VERIFICATION, MANIFEST_REQUESTED, NO_CACHE, NO_PROJECT_IMAGE,
    PROFILING_FLAG,
};
use sqlbuild_core::full_compile::main::full_compile_text::full_compile_text;
use sqlbuild_core::full_compile::models::FullCompile;
use std::path::PathBuf;

use pyo3::exceptions::PyOSError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyList, PyString};
use pyo3::{IntoPyObject, IntoPyObjectExt, pyfunction};
use sqlbuild_cache::project_reuse::constants::FAILED_COMPILED_DIRECTORY_NAME;
use sqlbuild_cli::replay::main::output_file_identities::output_file_identities;
use sqlbuild_cli::replay::main::write_launch_record::write_launch_record as write_record_file;
use sqlbuild_core::process_environment::constants::INVOCATION_CONTEXT_ENV;

use sqlbuild_cli::replay::constants::{LAUNCH_RECORD_DIRECTORY, LAUNCH_RECORD_FORMAT};
use sqlbuild_host::entries::models::{ExecutorHost, FacadeHost};

use crate::compile_command::_helpers::invocation::runtime_identity::invocation_identity;
use crate::compile_command::_helpers::invocation::runtime_identity::runtime_identity;
use crate::compile_command::constants::COMPILE_CACHE_DISABLE_ENV_VAR;
use crate::compile_command::constants::COMPILE_CACHE_DISABLE_VALUE;
use crate::compile_command::constants::COMPILE_COMMAND_NAME;
use crate::compile_command::constants::COMPILED_DIRECTORY_NAME;
use crate::compile_command::constants::COMPUTE_LOG_DIRECTORY_NAME;
use crate::compile_command::constants::EXCLUDED_DIRECTORIES;
use crate::compile_command::constants::MILLISECONDS_PER_SECOND;
use crate::compile_command::constants::MISSING_ENVIRONMENT_VALUE;
use crate::compile_command::constants::MISSING_FILE_DIGEST;
use crate::compile_command::constants::MISSING_PATH_MTIME_NS;
use crate::compile_command::constants::NATIVE_REUSE_DIRECTORY_NAME;
use crate::compile_command::constants::PRESENCE_ONLY_FILE_SUFFIXES;
use crate::compile_command::constants::PROJECT_CONFIG_FILENAMES;
use crate::compile_command::constants::PROJECT_ROOT_PATH_MTIME_NS;
use crate::compile_command::constants::RETIRED_REUSE_DIRECTORY_NAMES;
use crate::compile_command::constants::REUSE_BYPASS_TIMING;
use crate::compile_command::constants::REUSE_CHECK_TIMING;
use crate::compile_command::constants::REUSE_DISABLE_ENV_VAR;
use crate::compile_command::constants::REUSE_DISABLE_VALUE;
use crate::compile_command::constants::REUSE_HIT_MESSAGE;
use crate::compile_command::constants::REUSE_HIT_TIMING;
use crate::compile_command::constants::REUSE_LOGGER_NAME;
use crate::compile_command::constants::REUSE_MAX_ENTRY_BYTES;
use crate::compile_command::constants::REUSE_MAX_STORED_ENTRIES;
use crate::compile_command::constants::REUSE_MISS_TIMING;
use crate::compile_command::constants::TARGET_DIRECTORY_NAME;
use crate::compile_command::constants::TOTAL_TIMING;
use crate::compile_command::constants::TRACKED_ENVIRONMENT_PREFIXES;
use crate::compile_command::constants::UNTRACKED_ENVIRONMENT_NAMES;
use crate::compile_command::models::CompileReuseAttempt;
use crate::compile_delta::constants::DELTA_VERIFY_ENV_VAR;
use crate::compile_delta::constants::MISMATCH_EXIT_CODE;
use crate::compile_delta::main::driver::commit::commit;
use crate::compile_delta::main::driver::env_enabled::env_enabled;
use crate::compile_delta::main::driver::run::run;
use crate::compile_delta::main::driver::trace::trace;
use crate::compile_delta::main::verify::compiled_digests::compiled_digests;
use crate::compile_delta::main::verify::hold_expected::hold_expected;
use crate::compile_delta::main::verify::write_mismatch::write_mismatch;
use crate::compile_delta::models::DeltaOutcome;
use crate::compile_delta::models::Expected;
use crate::compile_driver::main::stages::compile_status::compile_status;
use crate::compile_driver::main::stages::elapsed_ms::elapsed_ms;
use crate::compile_driver::main::stages::monotonic::monotonic;
use crate::compile_driver::main::stages::run_compile_command::run_compile_command;
use crate::compile_outputs::main::check_compile_reuse::check_compile_reuse;
use crate::compile_outputs::models::ReuseCheckPy;
use crate::compile_outputs::models::ReuseRulesPy;
use crate::frontier::main::cache_directory::cache_directory;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::boundary::models::Status;
use sqlbuild_python_base::build_progress::main::progress::current_projector::current_projector;
use sqlbuild_python_base::build_progress::models::NativeProgressProjector;
use sqlbuild_python_base::build_progress::models::{PhaseProgress, PhaseRecorder};
use sqlbuild_python_base::cli::main::launch_record_path::launch_record_path;
use sqlbuild_python_base::compile_context::main::delta::reset::reset;
use sqlbuild_python_base::compile_context::main::delta::start_capture::start_capture;
use sqlbuild_python_base::compile_outputs::main::plain_json::plain_json;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::presentation_text::main::stdout_supports_color::stdout_supports_color;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::registry::native_attr::native_attr;
use sqlbuild_python_base::records::types::NativeAttr;
use sqlbuild_python_front::discovery::main::project::warn_deprecated_settings::warn_deprecated_settings;
use sqlbuild_python_front::macro_bridge::main::keep_delta_claim::keep_delta_claim;

const REUSE_REQUEST: FacadeHost = FacadeHost::CompileReuseRequest;
pub(crate) const HIT: &str = "hit";
const CHECKED_HIT: &str = "hit";
const CHECKED_BYPASS: &str = "bypass";
pub(crate) const MISS: &str = "miss";
/// The logging format that prints its one argument as given.
pub(crate) const LOG_TEXT: &str = "%s";
const BYPASS: &str = "bypass";

fn reuse_logger(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    imported(py, "logging", "getLogger")?.call1((REUSE_LOGGER_NAME,))
}

/// Log `argument` through the logging `format` at debug level on the compile reuse logger.
pub(crate) fn reuse_debug_with<'py>(
    py: Python<'py>,
    format: &str,
    argument: impl pyo3::IntoPyObject<'py>,
) -> PyResult<()> {
    let _ = reuse_logger(py)?.call_method1("debug", (format, argument))?;
    Ok(())
}

/// The reuse constants the native check, the stored compile and the launch record share.
pub(crate) fn reuse_rules(py: Python<'_>) -> PyResult<ReuseRulesPy> {
    let mut excluded_root: Vec<String> =
        native_attr(py, NativeAttr::CompileReuseExcludedRootDirectories)?
            .try_iter()?
            .map(|value| value?.extract())
            .collect::<PyResult<_>>()?;
    excluded_root.sort();
    Ok(ReuseRulesPy {
        excluded: EXCLUDED_DIRECTORIES.map(str::to_owned).into(),
        excluded_root,
        presence_suffixes: PRESENCE_ONLY_FILE_SUFFIXES.map(str::to_owned).into(),
        output_files: output_file_identities(),
        tracked_prefixes: TRACKED_ENVIRONMENT_PREFIXES.map(str::to_owned).into(),
        untracked_names: UNTRACKED_ENVIRONMENT_NAMES.map(str::to_owned).into(),
        disabling_variables: vec![
            (
                COMPILE_CACHE_DISABLE_ENV_VAR.to_owned(),
                COMPILE_CACHE_DISABLE_VALUE.to_owned(),
            ),
            (
                REUSE_DISABLE_ENV_VAR.to_owned(),
                REUSE_DISABLE_VALUE.to_owned(),
            ),
        ],
        config_filenames: PROJECT_CONFIG_FILENAMES.map(str::to_owned).into(),
        racy_window_ns: native_attr(py, NativeAttr::CompileReuseRacyWindowNs)?.extract()?,
        max_stored_entries: REUSE_MAX_STORED_ENTRIES as usize,
        max_entry_bytes: REUSE_MAX_ENTRY_BYTES as usize,
        missing_environment_value: MISSING_ENVIRONMENT_VALUE.to_owned(),
        missing_file_digest: MISSING_FILE_DIGEST.to_owned(),
        missing_path_mtime_ns: MISSING_PATH_MTIME_NS,
        project_root_path_mtime_ns: PROJECT_ROOT_PATH_MTIME_NS,
        compiled_root: PathBuf::from(TARGET_DIRECTORY_NAME).join(COMPILED_DIRECTORY_NAME),
        retired_directories: RETIRED_REUSE_DIRECTORY_NAMES.map(str::to_owned).into(),
    })
}

/// The launch record `sqb` replays this reusable compile from, as a JSON object.
fn launch_payload<'py>(
    attempt: &Bound<'py, PyAny>,
    native: &Bound<'py, PyAny>,
    key: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = attempt.py();
    let (invocation_digest, runtime, search_path): (
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
    ) = native.call_method0("launch_identity")?.extract()?;
    let project_dir: Bound<'py, PyAny> = native_field(attempt, "project_dir")?;
    let resolved: Bound<'py, PyAny> = project_dir.call_method0("resolve")?;
    let capture: Bound<'py, PyAny> = if py
        .import("sys")?
        .getattr("stdout")?
        .is_instance(&host_entry(py, ExecutorHost::TextComputeLogTee)?)?
    {
        let logs: Bound<'py, PyAny> = resolved
            .call_method1("__truediv__", (COMPUTE_LOG_DIRECTORY_NAME,))?
            .call_method0("resolve")?;
        let capture: Bound<'py, PyDict> = PyDict::new(py);
        capture.set_item("root", logs.str()?)?;
        capture.set_item("command", COMPILE_COMMAND_NAME)?;
        capture.set_item("project_dir", resolved.str()?)?;
        capture.set_item("target", native_field(attempt, "selected_target")?)?;
        capture.into_any()
    } else {
        py.None().into_bound(py)
    };
    let timings: Bound<'py, PyDict> = PyDict::new(py);
    for (key, name) in [
        ("hit", REUSE_HIT_TIMING),
        ("miss", REUSE_MISS_TIMING),
        ("bypass", REUSE_BYPASS_TIMING),
        ("check", REUSE_CHECK_TIMING),
        ("total", TOTAL_TIMING),
    ] {
        timings.set_item(key, name)?;
    }
    let payload: Bound<'py, PyDict> = PyDict::new(py);
    payload.set_item("format", LAUNCH_RECORD_FORMAT)?;
    payload.set_item("key", key)?;
    payload.set_item("project_dir", project_dir.str()?)?;
    payload.set_item("store_path", native.call_method0("store_path")?)?;
    payload.set_item("invocation_digest", invocation_digest)?;
    payload.set_item("runtime", runtime)?;
    payload.set_item("search_path", search_path)?;
    payload.set_item(
        "startup_inputs",
        host_entry(py, FacadeHost::StartupInputs)?.call0()?,
    )?;
    payload.set_item("json_output", native_field(attempt, "json_output")?)?;
    let native_rules: ReuseRulesPy = reuse_rules(py)?;
    let compiled_root = native_rules.compiled_root.clone().into_os_string();
    let rules: Bound<'py, PyDict> = native_rules.into_pyobject(py)?;
    rules.set_item("compiled_root", compiled_root)?;
    rules.del_item("output_files")?;
    payload.set_item("rules", rules)?;
    payload.set_item("capture", capture)?;
    payload.set_item("hit_message", PyList::new(py, REUSE_HIT_MESSAGE)?)?;
    payload.set_item("timings", timings)?;
    Ok(payload)
}

fn write_record(
    attempt: &Bound<'_, PyAny>,
    native: &Bound<'_, PyAny>,
    path: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let payload: Bound<'_, PyDict> = launch_payload(attempt, native, native_field(path, "stem")?)?;
    let text: String = plain_json(payload.as_any())?;
    let path: PathBuf = path.extract()?;
    write_record_file(&path, &text).map_err(PyErr::from)
}

/// Record this reusable compile for `sqb` when nothing it cannot replay took part.
pub(crate) fn write_launch_record(attempt: &Bound<'_, PyAny>) -> PyResult<()> {
    let py: Python<'_> = attempt.py();
    let path: Bound<'_, PyAny> = launch_record_path(py)?;
    let native: Bound<'_, PyAny> = native_field(attempt, "native")?;
    if path.is_none() || native.is_none() {
        return Ok(());
    }
    let environment: Bound<'_, PyAny> = imported(py, "os", "environ")?;
    if environment.contains(INVOCATION_CONTEXT_ENV)? {
        return Ok(());
    }
    let mut directory: Bound<'_, PyAny> = native_field(attempt, "project_dir")?;
    for part in LAUNCH_RECORD_DIRECTORY {
        directory = directory.call_method1("__truediv__", (part,))?;
    }
    if native_field(&path, "parent")?
        .call_method0("resolve")?
        .ne(directory.call_method0("resolve")?)?
    {
        return Ok(());
    }
    match write_record(attempt, &native, &path) {
        Err(error) if error.is_instance_of::<PyOSError>(py) => {
            reuse_logger(py)?.call_method(
                "debug",
                ("Compile reuse did not leave a launch record",),
                Some(&keywords(
                    py,
                    &[("exc_info", error.value(py).clone().into_any())],
                )?),
            )?;
            Ok(())
        }
        written => written,
    }
}

pub(crate) fn outcome<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    name.into_bound_py_any(py)
}

/// A `CompileReuseAttempt` with `fields`.
fn reuse_attempt<'py>(
    py: Python<'py>,
    fields: &[(&str, Bound<'py, PyAny>)],
) -> PyResult<Bound<'py, PyAny>> {
    call_with(py.get_type::<CompileReuseAttempt>().as_any(), fields)
}

/// The native reuse check request for this invocation.
fn reuse_check<'py>(
    request: &Bound<'py, PyAny>,
    project_dir: &Bound<'py, PyAny>,
) -> PyResult<ReuseCheckPy> {
    let py: Python<'py> = request.py();
    let flag = |name: &str| -> PyResult<bool> { native_field(request, name)?.is_truthy() };
    let use_color: bool = !flag("no_color")? && stdout_supports_color(py)?;
    let directory: PathBuf =
        cache_directory(&imported(py, "pathlib", "Path")?.call1((project_dir,))?)?.extract()?;
    Ok(ReuseCheckPy {
        project_dir: project_dir.extract()?,
        store_directory: directory.join(NATIVE_REUSE_DIRECTORY_NAME),
        selected_target: native_field(request, "selected_target")?.extract()?,
        invocation: invocation_identity(request, project_dir, use_color)?.extract()?,
        runtime: runtime_identity(py)?,
        search_path: py.import("sys")?.getattr("path")?.extract()?,
        bypass_requested: [
            ("no_cache", NO_CACHE),
            ("manifest", MANIFEST_REQUESTED),
            ("profiling", PROFILING_FLAG),
            ("debug", DEBUG),
        ]
        .into_iter()
        .find_map(|(name, reason)| match flag(name) {
            Ok(true) => Some(Ok(reason.name.to_owned())),
            Ok(false) => None,
            Err(error) => Some(Err(error)),
        })
        .transpose()?,
        json_output: native_field(request, "json_output")?.extract()?,
        rules: reuse_rules(py)?,
    })
}

/// `print(text, file=sys.stderr)`.
pub(crate) fn print_stderr(py: Python<'_>, text: &Bound<'_, PyAny>) -> PyResult<()> {
    py.import("builtins")?.getattr("print")?.call(
        (text,),
        Some(&keywords(
            py,
            &[("file", py.import("sys")?.getattr("stderr")?)],
        )?),
    )?;
    Ok(())
}

/// `fields` with each override replacing the field of the same name, as `dataclasses.replace`.
fn overridden<'py>(
    mut fields: Vec<(&'static str, Bound<'py, PyAny>)>,
    overrides: Vec<(&'static str, Bound<'py, PyAny>)>,
) -> Vec<(&'static str, Bound<'py, PyAny>)> {
    for (name, value) in overrides {
        match fields.iter_mut().find(|field| field.0 == name) {
            Some(field) => field.1 = value,
            None => fields.push((name, value)),
        }
    }
    fields
}

/// Replay the stored compile on a hit; the missed attempt when it cannot be replayed.
fn replayed<'py>(
    (native, project_dir): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    missed: Vec<(&'static str, Bound<'py, PyAny>)>,
    (started, json_output): (f64, bool),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = native.py();
    let check_ms: i64 = elapsed_ms(py, started)?;
    let timings: Vec<(&str, i64)> = vec![
        (REUSE_HIT_TIMING, 1),
        (REUSE_MISS_TIMING, 0),
        (REUSE_BYPASS_TIMING, 0),
        (REUSE_CHECK_TIMING, check_ms),
        (TOTAL_TIMING, elapsed_ms(py, started)?),
    ];
    let rows: Bound<'py, PyList> = if json_output {
        PyList::new(py, timings)?
    } else {
        PyList::empty(py)
    };
    let replay: Bound<'py, PyAny> = native.call_method1("replay", (rows,))?;
    if replay.is_none() {
        return reuse_attempt(
            py,
            &overridden(missed, vec![("check_ms", 0_i64.into_bound_py_any(py)?)]),
        );
    }
    let (stdout, stderr_lines, exit_code): (
        Bound<'py, PyString>,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
    ) = replay.extract()?;
    let [prefix, suffix] = REUSE_HIT_MESSAGE;
    let seconds: f64 = check_ms as f64 / MILLISECONDS_PER_SECOND;
    print_stderr(
        py,
        &format!("{prefix}{seconds:.1}{suffix}").into_bound_py_any(py)?,
    )?;
    warn_deprecated_settings(py, project_dir)?;
    for line in stderr_lines.try_iter()? {
        print_stderr(py, &line?)?;
    }
    let output: Bound<'py, PyAny> = py.import("sys")?.getattr("stdout")?;
    output.call_method1("write", (stdout,))?;
    output.call_method0("flush")?;
    reuse_attempt(
        py,
        &overridden(
            missed,
            vec![
                ("outcome", outcome(py, HIT)?),
                ("check_ms", check_ms.into_bound_py_any(py)?),
                ("exit_code", exit_code),
            ],
        ),
    )
}

/// Replay the stored compile when every input matches, otherwise prepare to store one.
#[pyfunction]
#[pyo3(signature = (*, request))]
pub(crate) fn attempt_compile_reuse<'py>(
    request: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = request.py();
    let started: f64 = monotonic(py)?;
    let requested: Bound<'py, PyAny> = native_field(request, "project_dir")?;
    let project_dir: Bound<'py, PyAny> =
        imported(py, "os.path", "abspath")?.call1((if requested.is_none() {
            imported(py, "os", "getcwd")?.call0()?
        } else {
            requested
        },))?;
    let native: Bound<'py, PyAny> = check_compile_reuse(py, reuse_check(request, &project_dir)?)
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    let checked: String = native.call_method0("outcome")?.extract()?;
    let json_output: Bound<'py, PyAny> = native_field(request, "json_output")?;
    let project_path: Bound<'py, PyAny> =
        imported(py, "pathlib", "Path")?.call1((&project_dir,))?;
    let mut base: Vec<(&'static str, Bound<'py, PyAny>)> = vec![
        ("project_dir", project_path.clone()),
        ("started", started.into_bound_py_any(py)?),
        ("selected_target", native_field(request, "selected_target")?),
        ("json_output", json_output.clone()),
    ];
    if checked == CHECKED_BYPASS {
        base.push(("outcome", outcome(py, BYPASS)?));
        let reason: Option<&'static str> = native
            .cast::<NativeReuseAttempt>()?
            .get()
            .with_attempt(|attempt| match attempt.delta {
                DeltaCandidate::Unavailable(reason) => Some(reason.name),
                DeltaCandidate::Files(_) => None,
            })?;
        base.push(("bypass_reason", reason.into_bound_py_any(py)?));
        return reuse_attempt(py, &base);
    }
    reuse_debug_with(
        py,
        "Compile reuse check digested %d project files",
        native.call_method0("digested_files")?,
    )?;
    let check_ms: i64 = if native.call_method0("replay_failed")?.is_truthy()? {
        0
    } else {
        elapsed_ms(py, started)?
    };
    base.extend([
        ("outcome", outcome(py, MISS)?),
        (
            "entry_path",
            imported(py, "pathlib", "Path")?.call1((native.call_method0("store_path")?,))?,
        ),
        ("native", native.clone()),
        ("check_ms", check_ms.into_bound_py_any(py)?),
    ]);
    if checked != CHECKED_HIT {
        return reuse_attempt(py, &base);
    }
    let attempt: Bound<'py, PyAny> = replayed(
        (&native, &project_path),
        base,
        (started, json_output.is_truthy()?),
    )?;
    if native_field(&attempt, "outcome")?.eq(outcome(py, HIT)?)? {
        write_launch_record(&attempt)?;
    }
    Ok(attempt)
}

/// The compile command choices that decide whether and how a compile is reused.
pub(crate) fn reuse_request<'py>(request: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = request.py();
    let flags: Bound<'py, PyAny> = native_field(request, "profile_flags")?;
    let mut profiling: bool = false;
    for name in [
        "skip_discovery_sql_analysis",
        "skip_column_inference",
        "skip_contracts",
        "skip_write",
    ] {
        profiling = profiling || native_field(&flags, name)?.is_truthy()?;
    }
    let mut fields: Vec<(&str, Bound<'py, PyAny>)> = Vec::new();
    for name in [
        "project_dir",
        "selected_target",
        "json_output",
        "no_color",
        "manifest",
        "dag_path",
        "defer_to",
        "no_cache",
        "no_sql_validation",
    ] {
        fields.push((name, native_field(request, name)?));
    }
    fields.push((
        "lineage_mode",
        native_field(request, "lineage_mode")?
            .getattr("value")?
            .str()?
            .into_any(),
    ));
    for name in ["select", "exclude", "cli_vars", "debug"] {
        fields.push((name, native_field(request, name)?));
    }
    fields.push(("profiling", profiling.into_bound_py_any(py)?));
    call_with(&host_entry(py, REUSE_REQUEST)?, &fields)
}

/// Compile the changed files as a delta when it can, otherwise (or to verify it) in full.
pub(crate) fn compiled_with_delta<'py>(
    request: &Bound<'py, PyAny>,
    attempt: &Bound<'py, PyAny>,
) -> PyResult<i64> {
    let py: Python<'py> = request.py();
    let verifying: bool = env_enabled(DELTA_VERIFY_ENV_VAR);
    let started: f64 = monotonic(py)?;
    let projector: Option<pyo3::Py<NativeProgressProjector>> = current_projector(py)?;
    if let Some(projector) = &projector {
        projector.get().hold_lines();
    }
    let held_phases: PhaseRecorder = PhaseRecorder::new();
    let ran: PyResult<DeltaOutcome<'py>> = run(request, attempt, &held_phases);
    let phases: Vec<PhaseProgress> = held_phases.take();
    let held: Vec<String> = projector
        .as_ref()
        .map(|projector| projector.get().release_lines())
        .unwrap_or_default();
    let delta: DeltaOutcome<'py> = match ran {
        Ok(delta) => delta,
        Err(error) => DeltaOutcome::Fallback(FullCompile {
            reason: EDIT_COMPILE_FAILED,
            detail: Some(error.to_string()),
        }),
    };
    let write_held = || -> PyResult<()> {
        if let Some(projector) = &projector {
            projector.get().write_held(py, &held)?;
        }
        replay_phases(request, &phases)
    };
    reset();
    let project_dir: Bound<'py, PyAny> = native_field(attempt, "project_dir")?;
    let cache: Bound<'py, PyAny> = cache_directory(&project_dir)?;
    let compiled_root: PathBuf = std::path::absolute(
        project_dir
            .extract::<PathBuf>()?
            .join(TARGET_DIRECTORY_NAME)
            .join(COMPILED_DIRECTORY_NAME),
    )?;
    let failed_root: PathBuf = compiled_root.with_file_name(FAILED_COMPILED_DIRECTORY_NAME);
    match delta {
        DeltaOutcome::Finished(finished) if !verifying => {
            keep_delta_claim();
            write_held()?;
            let (files, models) = (finished.changed_files, finished.rerun_models);
            let committing: std::time::Instant = std::time::Instant::now();
            let code: i64 = commit(*finished, (request, attempt))?;
            trace(py, "delta record and print", committing)?;
            let seconds: f64 = elapsed_ms(py, started)? as f64 / MILLISECONDS_PER_SECOND;
            print_stderr(
                py,
                &format!(
                    "Compiled {files} changed file(s) against the previous compile ({models} model(s), {seconds:.1}s)"
                )
                .into_bound_py_any(py)?,
            )?;
            return Ok(code);
        }
        DeltaOutcome::Raised(error) if !verifying => {
            keep_delta_claim();
            write_held()?;
            return Err(error);
        }
        DeltaOutcome::Fallback(full) => {
            reuse_debug(
                py,
                &format!(
                    "Delta compile fell back ({}): {}",
                    full.reason.name,
                    full_compile_text(&full)
                ),
            )?;
            start_capture();
            if full.reason == NO_PROJECT_IMAGE {
                defer(Undecided::NoImage, edited_files(attempt)?);
            } else {
                announce(py, full, edited_files(attempt)?)?;
            }
            return run_compile_command(py, request.clone(), Some(attempt.clone()));
        }
        DeltaOutcome::Elsewhere(seen) => {
            reuse_debug(
                py,
                "Delta compile fell back: diagnostics outside the changed files differ",
            )?;
            start_capture();
            defer(Undecided::Elsewhere(seen), edited_files(attempt)?);
            return run_compile_command(py, request.clone(), Some(attempt.clone()));
        }
        DeltaOutcome::Finished(finished) => hold_expected(Expected {
            stdout: Some(finished.stdout.clone()),
            exit_code: Some(finished.phases.0.exit_code),
            artifacts_written: finished.phases.0.artifacts_written,
            raised: None,
            compiled: compiled_digests(&compiled_root),
            compiled_root: compiled_root.to_string_lossy().into_owned(),
            failed: compiled_digests(&failed_root),
            failed_root: failed_root.to_string_lossy().into_owned(),
        }),
        DeltaOutcome::Raised(error) => hold_expected(Expected {
            raised: Some(error.to_string()),
            compiled_root: compiled_root.to_string_lossy().into_owned(),
            failed_root: failed_root.to_string_lossy().into_owned(),
            ..Expected::default()
        }),
    }
    start_capture();
    announce(py, EDIT_VERIFICATION.into(), Vec::new())?;
    let full: PyResult<i64> = run_compile_command(py, request.clone(), Some(attempt.clone()));
    let raised: Option<String> = full.as_ref().err().map(ToString::to_string);
    let differences: Vec<String> =
        crate::compile_delta::main::verify::differences::differences(raised);
    if differences.is_empty() {
        print_stderr(py, &"delta compile verified".into_bound_py_any(py)?)?;
        return full;
    }
    let cache_dir: PathBuf = cache.extract()?;
    write_mismatch(&cache_dir, &differences);
    for difference in &differences {
        print_stderr(
            py,
            &format!("delta compile mismatch: {difference}").into_bound_py_any(py)?,
        )?;
    }
    full?;
    Ok(MISMATCH_EXIT_CODE)
}

/// Show the phases a delta compile held, as the full compile it stands for shows them.
fn replay_phases(request: &Bound<'_, PyAny>, phases: &[PhaseProgress]) -> PyResult<()> {
    if phases.is_empty() {
        return Ok(());
    }
    let status: Status<'_> = Status(compile_status(request)?);
    for phase in phases {
        status.phase(phase.clone())?;
    }
    status.close_phases()
}
