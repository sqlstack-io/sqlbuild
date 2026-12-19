//! The `sqb` entry: invocation scopes, parsing, observed dispatch and the error projection.

use sqlbuild_python_base::command_runtime::models::CommandAdapterScope;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use pyo3::exceptions::{PyException, PyKeyboardInterrupt, PySystemExit};
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyErr, PyModule, PyResult, Python};
use pyo3::types::{
    PyBool, PyCFunction, PyDateTime, PyDict, PyDictMethods, PyInt, PyList, PyString,
    PyStringMethods, PyTuple, PyTypeMethods, PyTzInfo,
};
use pyo3::wrap_pyfunction;
use pyo3::{IntoPyObjectExt, pyfunction};
use sqlbuild_cli::dispatch::main::failure_report::failure_report;
use sqlbuild_cli::dispatch::main::invocation_policy::invocation_policy;
use sqlbuild_cli::dispatch::models::{CommandFacts, CommandFailure, InvocationPolicy};
use sqlbuild_python_front::discovered_sets::main::set_discovery_source::set_discovery_source;
use sqlbuild_python_front::discovered_sets::models::{DiscoverySource, LiveDiscovery, Rediscover};

use sqlbuild_host::entries::models::{ExecutorHost, FacadeHost};
use sqlbuild_orchestration::runs::models::RunOutcome;

use sqlbuild_python_base::build_progress::main::transient_lines::shared_transient_line_coordinator::shared_transient_line_coordinator;
use crate::bindings::_helpers::cli::argv::parse_cli_invocation;
use crate::bindings::_helpers::cli::dispatch::{command_facts, dispatch_command};
use crate::bindings::_helpers::cli::failure_cause::{
    FailureCause, failure_cause, report_failure_cause, take_failure_cause,
};
use sqlbuild_python_base::cli::main::offer_launch_record::offer_launch_record;
use crate::bindings::_helpers::cli::machine_output::take_machine_output_written;
use sqlbuild_analysis::graph::constants::PLANNER_DEFAULT_CODE;
use sqlbuild_cli::adhoc::main::recorded_settings::recorded_settings;
use sqlbuild_python_project::job_settings::main::job_settings_argv::job_settings_argv;
use sqlbuild_python_compile::compile_driver::main::setup::local_group_build::local_group_build;
use sqlbuild_python_planner::planner_phases::main::outputs::with_group_upstream::with_group_upstream;
use sqlbuild_python_project::project_snapshot::main::with_local_member::with_local_member;
use sqlbuild_python_project::project_snapshot::models::LocalMemberBuild;
use sqlbuild_python_project::planner_selection::main::inherited_command_argv::inherited_command_argv;
use sqlbuild_cli::run_selectors::main::inherited_window::inherited_window;
use crate::bindings::_helpers::cli::inherited_window::with_inherited_window;
use sqlbuild_python_project::job_settings::main::with_given_settings::with_given_settings;
use crate::bindings::_helpers::cli::observability::{
    CliObservabilityScope, cli_observability_scope,
};
use crate::bindings::_helpers::cli::termination::{
    CommandTerminated, TERMINATED_MESSAGE, TerminationHandler, handle_sigterm, interrupting_signal,
    signal_exit_code, terminated, terminated_exit,
};
use sqlbuild_python_compile::compile_command::constants::COMPILE_COMMAND_NAME;
use sqlbuild_python_compile::compile_command::main::invocation::format_compile_error_json::format_compile_error_json;
use crate::bindings::_helpers::cost_report::attribution::take_cost_status;
use crate::bindings::_helpers::cost_report::deferred::collect_deferred_cost_after_finish;
use sqlbuild_python_project::project_snapshot::main::control_server_lost::control_server_lost;
use crate::bindings::_helpers::diff_report::output::render_diff_error_json;
use sqlbuild_python_base::native_host::models::InterruptHandler;
use sqlbuild_python_base::native_host::main::interrupted::interrupted;
use sqlbuild_python_output::output_capture::main::invocation_context::invocation_context;
use sqlbuild_python_base::presentation_text::main::stdout_supports_color::stdout_supports_color;
use sqlbuild_python_output::recall::main::write_stderr::write_stderr;
use sqlbuild_python_output::recall::constants::JSON_FORMAT;
use sqlbuild_python_output::recall::constants::RECALL_SETTINGS_CODE;
use sqlbuild_python_output::recall::main::escaped_text::escaped_text;
use sqlbuild_python_output::recall::models::InvocationRecall;
use sqlbuild_python_output::recall::main::effective_selection::effective_selection;
use sqlbuild_python_output::recall::main::finish_invocation_recall::finish_invocation_recall;
use sqlbuild_python_output::recall::main::start_invocation_recall::start_invocation_recall;
use sqlbuild_python_output::recall::models::RecallLifecycleSink;
use sqlbuild_python_output::recall::main::publish_lifecycle_event::publish_lifecycle_event;
use sqlbuild_python_compile::rules::constants::DEFAULT_RULES_NOTICE_ATTR;
use crate::bindings::_helpers::workspace_commands::commands::maintain_sqlbuild_skills;
use sqlbuild_cli::launcher::constants::LAUNCH_RECORD_OPTION;
use sqlbuild_core::cli_text::main::format_coded_error::format_coded_error;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::failure_reason::failure_reason;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::main::redirect_stdout_to_stderr::redirect_stdout_to_stderr;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

const NO_COLOR_OPTION: &str = "--no-color";
const CLI_LOGGER: &str = "sqlbuild.cli";
const UNKNOWN_COMMAND: &str = "unknown";
/// The command a job group selection builds member by member.
const BUILD_COMMAND: &str = "build";
const DIFF_PUBLICATION_CODE: &str = "C257";
const DIFF_EXECUTION_STATUS: &str = "execution_failed";
const DIFF_OUTCOME_PREFIX: &str = "Query diff outcome  ";
const ERROR_MESSAGE_CHARACTERS: usize = 500;
/// The error type recorded when a raised error cannot be read.
const FALLBACK_ERROR_TYPE: &str = "Exception";
/// Expected staying-Python command failures, loaded only once a command raised.
const EXPECTED_COMMAND_FAILURES: [ExecutorHost; 4] = [
    ExecutorHost::AuditExecutionError,
    ExecutorHost::ExecutionDurationLimitError,
    ExecutorHost::WarehouseConnectionError,
    ExecutorHost::TemporaryTestFunctionError,
];
/// Expected native command failures.
const EXPECTED_NATIVE_FAILURES: [ErrorId; 2] = [ErrorId::Discovery, ErrorId::SpecConfig];

/// One parsed invocation: its namespace, injected handlers and error colour.
struct Invocation<'py> {
    args: Bound<'py, PyAny>,
    handlers: Option<Bound<'py, PyAny>>,
    use_color: bool,
    facts: CommandFacts,
    recall: InvocationRecall,
    /// Why the command can't start from the past run it selects from, reported as its failure.
    refusal: Option<String>,
}

impl<'py> Invocation<'py> {
    fn py(&self) -> Python<'py> {
        self.args.py()
    }

    fn command_is(&self, name: &str) -> bool {
        self.facts.command.as_deref() == Some(name)
    }

    fn flag(&self, name: &str) -> PyResult<bool> {
        self.args.getattr(name)?.is_truthy()
    }

    fn project_dir(&self) -> PyResult<Bound<'py, PyAny>> {
        project_path(&self.args.getattr("project_dir")?)
    }

    fn command_name(&self) -> String {
        self.facts
            .command
            .clone()
            .unwrap_or_else(|| UNKNOWN_COMMAND.to_owned())
    }
}

/// The `Path` of the `--project-dir` value `raw`, the working directory when it is `None`.
fn project_path<'py>(raw: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let path: Bound<'py, PyAny> = imported(raw.py(), "pathlib", "Path")?;
    if raw.is_none() {
        path.call_method0("cwd")
    } else {
        path.call1((raw,))
    }
}

/// `print(value, file=sys.<stream>, end=<end>)`.
fn print_object(value: &Bound<'_, PyAny>, stream: Option<&str>, end: Option<&str>) -> PyResult<()> {
    let py: Python<'_> = value.py();
    let keywords: Bound<'_, PyDict> = PyDict::new(py);
    if let Some(stream) = stream {
        keywords.set_item("file", py.import("sys")?.getattr(stream)?)?;
    }
    if let Some(end) = end {
        keywords.set_item("end", end)?;
    }
    imported(py, "builtins", "print")?.call((value,), Some(&keywords))?;
    Ok(())
}

/// `(code, message, help)` of an expected error as printable strings, lone surrogates escaped.
fn error_parts<'py>(
    error: &Bound<'py, PyAny>,
    fallback_code: &str,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let py: Python<'py> = error.py();
    let printable = |text: Bound<'py, PyString>| -> PyResult<Bound<'py, PyAny>> {
        Ok(PyString::new(py, &escaped_text(&text)?).into_any())
    };
    let code: Bound<'py, PyAny> = match error.getattr_opt("code")? {
        Some(code) => printable(code.str()?)?,
        None => PyString::new(py, fallback_code).into_any(),
    };
    let message: Bound<'py, PyAny> = match error.getattr_opt("message")? {
        Some(message) => printable(message.str()?)?,
        None => printable(error.str()?)?,
    };
    let help: Bound<'py, PyAny> = match error.getattr_opt("help")? {
        Some(help) if !help.is_none() => printable(help.str()?)?,
        _ => py.None().into_bound(py),
    };
    Ok((code, message, help))
}

/// Print the coded error text of `error` to stderr.
fn print_expected_error(
    invocation: &Invocation<'_>,
    error: &Bound<'_, PyAny>,
    fallback_code: &str,
) -> PyResult<()> {
    let py: Python<'_> = invocation.py();
    let (code, message, help) = error_parts(error, fallback_code)?;
    let help: Option<String> = if help.is_none() {
        None
    } else {
        Some(help.extract()?)
    };
    let text: String = format_coded_error(
        (
            &code.extract::<String>()?,
            &message.extract::<String>()?,
            help.as_deref(),
        ),
        true,
        CliStyle {
            use_color: invocation.use_color,
        },
    );
    let notice: Option<String> = match error.getattr_opt(DEFAULT_RULES_NOTICE_ATTR)? {
        Some(notice) if !machine_output(invocation)? => Some(notice.extract()?),
        _ => None,
    };
    let text: String = match notice {
        Some(notice) => format!("{text}\n\n{notice}"),
        None => text,
    };
    print_object(
        &PyString::new(py, &format!("{text}\n")).into_any(),
        Some("stderr"),
        None,
    )
}

/// Whether the command was asked for JSON output.
fn machine_output(invocation: &Invocation<'_>) -> PyResult<bool> {
    match invocation.args.getattr_opt("json")? {
        Some(json) => json.is_truthy(),
        None => Ok(false),
    }
}

/// The compile JSON error document `sqb compile --json` prints for a failure.
fn write_compile_machine_error(
    invocation: &Invocation<'_>,
    error: &Bound<'_, PyAny>,
    fallback_code: &str,
) -> PyResult<()> {
    if !invocation.command_is("compile") || !invocation.flag("json")? {
        return Ok(());
    }
    let py: Python<'_> = invocation.py();
    let (code, message, help) = error_parts(error, fallback_code)?;
    let location: Bound<'_, PyAny> = error
        .getattr_opt("location")?
        .unwrap_or_else(|| py.None().into_bound(py));
    let location: Bound<'_, PyAny> =
        if location.is_instance(&record_class(py, RecordId::SourceLocation)?)? {
            location
        } else {
            py.None().into_bound(py)
        };
    let document: Bound<'_, PyAny> = format_compile_error_json(
        code,
        message,
        help,
        Some(location).filter(|value| !value.is_none()),
    )
    .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?;
    print_object(&document, None, None)
}

/// With `sqb recall … --json`, `--json` on `sqb plan`, `sqb rename` or `sqb mv`, or `sqb janitor --json` (before it printed its own document), the failure as `{"error": {"code", "message", "help"}}` on stdout, so callers parsing the output read the error instead of failing to parse it.
fn write_machine_error(
    invocation: &Invocation<'_>,
    error: &Bound<'_, PyAny>,
    fallback_code: &str,
) -> PyResult<()> {
    let json_output: bool = if invocation.command_is("recall") {
        let format: Option<String> = invocation
            .args
            .getattr_opt("recall_format")?
            .map(|format| format.extract::<Option<String>>())
            .transpose()?
            .flatten();
        format.as_deref() == Some(JSON_FORMAT)
    } else if invocation.command_is("janitor") {
        invocation.flag("json")? && !take_machine_output_written()
    } else {
        (invocation.command_is("plan")
            || invocation.command_is("rename")
            || invocation.command_is("mv"))
            && invocation.flag("json")?
    };
    if !json_output {
        return Ok(());
    }
    let (code, message, help) = error_parts(error, fallback_code)?;
    let help: Option<String> = if help.is_none() {
        None
    } else {
        Some(help.str()?.to_string())
    };
    let mut fields = serde_json::json!({
        "code": code.str()?.to_string(),
        "message": message.str()?.to_string(),
        "help": help,
    });
    if let Some(missing) = error
        .getattr_opt("missing")?
        .filter(|value| !value.is_none())
    {
        fields["missing"] = serde_json::json!(missing.extract::<Vec<String>>()?);
    }
    let document = serde_json::json!({ "error": fields });
    print_object(
        &PyString::new(invocation.py(), &document.to_string()).into_any(),
        None,
        None,
    )
}

fn render_diff_error<'py>(
    py: Python<'py>,
    status_code_message: (Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>),
    (help_text, size_guard): (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
) -> PyResult<Bound<'py, PyAny>> {
    render_diff_error_json(status_code_message, help_text, size_guard)
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))
}

/// The diff JSON error document, and the publication error that replaces `error` if any.
fn write_diff_machine_error<'py>(
    invocation: &Invocation<'py>,
    error: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if !invocation.command_is("diff") {
        return Ok(None);
    }
    let py: Python<'py> = invocation.py();
    let json_stdout: bool = invocation.flag("json")?;
    let json_path: Bound<'py, PyAny> = native_field(&invocation.args, "json_output")?;
    if !json_stdout && json_path.is_none() {
        return Ok(None);
    }
    let status: Bound<'py, PyAny> = match error.getattr_opt("status")? {
        Some(status) => status.str()?.into_any(),
        None => PyString::new(py, DIFF_EXECUTION_STATUS).into_any(),
    };
    let size_guard: Bound<'py, PyAny> = error
        .getattr_opt("details")?
        .unwrap_or_else(|| py.None().into_bound(py));
    let payload: Bound<'py, PyAny> = render_diff_error(
        py,
        (
            status,
            native_field(error, "code")?,
            native_field(error, "message")?,
        ),
        (Some(native_field(error, "help")?), Some(size_guard)),
    )?;
    if !json_path.is_none() {
        let published: PyResult<()> = (|| {
            let parent: Bound<'py, PyAny> = native_field(&json_path, "parent")?;
            let options: Bound<'py, PyDict> = PyDict::new(py);
            options.set_item("parents", true)?;
            options.set_item("exist_ok", true)?;
            parent.call_method("mkdir", (), Some(&options))?;
            let encoding: Bound<'py, PyDict> = PyDict::new(py);
            encoding.set_item("encoding", "utf-8")?;
            json_path.call_method("write_text", (payload.add("\n")?,), Some(&encoding))?;
            Ok(())
        })();
        if let Err(output_error) = published {
            let value: Bound<'py, PyAny> = output_error.value(py).clone().into_any();
            if !value.is_instance_of::<pyo3::exceptions::PyOSError>()
                && !value.is_instance_of::<pyo3::exceptions::PyUnicodeError>()
            {
                return Err(output_error);
            }
            let keywords: Bound<'py, PyDict> = PyDict::new(py);
            keywords.set_item("code", DIFF_PUBLICATION_CODE)?;
            let publication: Bound<'py, PyAny> = error_class(py, ErrorId::QueryDiffExecution)?
                .call(
                    (format!(
                        "failed to publish query diff output: {}",
                        value.str()?
                    ),),
                    Some(&keywords),
                )?;
            if json_stdout {
                let document: Bound<'py, PyAny> = render_diff_error(
                    py,
                    (
                        native_field(&publication, "status")?,
                        native_field(&publication, "code")?,
                        native_field(&publication, "message")?,
                    ),
                    (None, None),
                )?;
                print_object(&document, None, None)?;
            }
            return Ok(Some(publication));
        }
    }
    if json_stdout {
        print_object(&payload, None, None)?;
    }
    Ok(None)
}

/// Log `error` with its traceback at error level, as `logger.exception` does.
fn log_failure(py: Python<'_>, message: &str, error: &Bound<'_, PyAny>) -> PyResult<()> {
    let keywords: Bound<'_, PyDict> = PyDict::new(py);
    keywords.set_item("exc_info", error)?;
    py.import("logging")?
        .getattr("getLogger")?
        .call1((CLI_LOGGER,))?
        .call_method("error", (message,), Some(&keywords))?;
    Ok(())
}

fn exit<'py>(py: Python<'py>, code: i64) -> PyResult<Bound<'py, PyAny>> {
    code.into_bound_py_any(py)
}

/// The kind of expected failure `error` is, or `None` when it propagates. Every expected failure is an `Exception`, so Ctrl+C and SIGTERM propagate without loading the staying-Python failure classes.
fn failure_kind(py: Python<'_>, error: &Bound<'_, PyAny>) -> PyResult<Option<CommandFailure>> {
    if !error.is_instance_of::<PyException>() {
        return Ok(None);
    }
    if error.is_instance(&error_class(py, ErrorId::CliUser)?)?
        || error.is_instance(&error_class(py, ErrorId::Rules)?)?
    {
        return Ok(Some(CommandFailure::User));
    }
    if error.is_instance(&error_class(py, ErrorId::Lint)?)? {
        return Ok(Some(CommandFailure::Lint));
    }
    if error.is_instance_of::<pyo3::exceptions::PyValueError>() {
        return Ok(Some(CommandFailure::Command));
    }
    for failure in EXPECTED_COMMAND_FAILURES {
        if error.is_instance(&host_entry(py, failure)?)? {
            return Ok(Some(CommandFailure::Command));
        }
    }
    for native in EXPECTED_NATIVE_FAILURES {
        if error.is_instance(&error_class(py, native)?)? {
            return Ok(Some(CommandFailure::Command));
        }
    }
    Ok(None)
}

/// Report one expected failure and return the command's exit code.
fn report_failure<'py>(
    invocation: &Invocation<'py>,
    error: Bound<'py, PyAny>,
    kind: CommandFailure,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = invocation.py();
    let (fallback_code, log_message) = failure_report(kind);
    log_failure(py, log_message, &error)?;
    let user_error_class: Bound<'py, PyAny> = error_class(py, ErrorId::CliUser)?;
    let is_user_error: bool = error.is_instance(&user_error_class)?;
    let effective: Bound<'py, PyAny> = if is_user_error {
        write_diff_machine_error(invocation, &error)?.unwrap_or(error)
    } else {
        error
    };
    write_compile_machine_error(invocation, &effective, fallback_code)?;
    write_machine_error(invocation, &effective, fallback_code)?;
    let (code, message, help) = error_parts(&effective, fallback_code)?;
    report_failure_cause(FailureCause {
        error_type: effective.get_type().name()?.to_string(),
        error_code: code.extract()?,
        message: message.extract()?,
        help: help.extract()?,
    });
    if effective.is_instance(&error_class(py, ErrorId::QueryDiffOutcome)?)? {
        let line: Bound<'py, PyAny> = PyString::new(py, DIFF_OUTCOME_PREFIX)
            .into_any()
            .add(native_field(&effective, "status")?.str()?)?;
        print_object(&line, Some("stderr"), None)?;
    }
    print_expected_error(invocation, &effective, fallback_code)?;
    if effective.is_instance(&user_error_class)? {
        let code: Bound<'py, PyAny> = effective
            .getattr_opt("exit_code")?
            .unwrap_or_else(|| PyInt::new(py, 1).into_any());
        return py.get_type::<PyInt>().call1((code,));
    }
    exit(py, 1)
}

/// Check or refresh installed SQLBuild skills, printing what changed.
fn report_skill_freshness(invocation: &Invocation<'_>, policy: InvocationPolicy) -> PyResult<()> {
    if !policy.maintains_skills {
        return Ok(());
    }
    let py: Python<'_> = invocation.py();
    let project_dir: Bound<'_, PyAny> = invocation.project_dir()?;
    let result: Bound<'_, PyAny> =
        match maintain_sqlbuild_skills(py, project_dir.extract::<std::path::PathBuf>()?) {
            Ok(result) => result,
            Err(error) => {
                let value: Bound<'_, PyAny> = error.value(py).clone().into_any();
                if value.is_instance(&error_class(py, ErrorId::CliUser)?)?
                    || value.is_instance_of::<pyo3::exceptions::PyOSError>()
                    || value.is_instance_of::<pyo3::exceptions::PyUnicodeError>()
                {
                    return Ok(());
                }
                return Err(error);
            }
        };
    let message: Bound<'_, PyAny> = native_field(&result, "message")?;
    if message.is_truthy()? {
        print_object(&message, Some("stderr"), Some(""))?;
    }
    Ok(())
}

fn lifecycle_event<'py>(
    py: Python<'py>,
    event_type: &str,
    payload: Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    call_with(
        &host_entry(py, ExecutorHost::CreateLifecycleEvent)?,
        &[
            ("event_type", PyString::new(py, event_type).into_any()),
            ("payload", payload.into_any()),
        ],
    )
}

/// Install the discovered Recall replacement sinks, release the context row, and subscribe the session to every lifecycle fact and SQL artifact.
fn subscribe_recall(
    (scope, dispatcher): (&Bound<'_, CliObservabilityScope>, &Bound<'_, PyAny>),
    recall: &InvocationRecall,
) -> PyResult<()> {
    let Some(session) = recall.session.clone() else {
        return Ok(());
    };
    let py: Python<'_> = dispatcher.py();
    let (lifecycle, output) = scope.get().recall_sinks(py)?;
    let filter_active: bool = recall
        .replacements
        .configure(&session, (&lifecycle, &output))?;
    session.publish_context(filter_active);
    let sink = Bound::new(
        py,
        RecallLifecycleSink {
            session,
            replacements: Arc::clone(&recall.replacements),
            running_sql: Arc::default(),
            invocation_events: Arc::clone(&recall.invocation_events),
        },
    )?;
    dispatcher.call_method1("subscribe_history", (sink,))?;
    Ok(())
}

/// `target`, `adapter` and `selection_count` of the started invocation, when known; the count includes what selector files list.
fn add_invocation_context(
    invocation: &Invocation<'_>,
    payload: &Bound<'_, PyDict>,
) -> PyResult<()> {
    if let Some(target) = &invocation.recall.target {
        payload.set_item("target", target)?;
    }
    if let Some(adapter) = &invocation.recall.adapter {
        payload.set_item("adapter", adapter)?;
    }
    let select: Bound<'_, PyAny> = invocation.args.getattr("select")?;
    if !select.is_none() {
        let (selectors, _) = effective_selection(&invocation.args)?;
        payload.set_item("selection_count", selectors.len())?;
    }
    Ok(())
}

/// The first line of `message`, at most [`ERROR_MESSAGE_CHARACTERS`] characters.
fn short_message(message: &str) -> String {
    let line: &str = message.lines().next().unwrap_or_default().trim();
    line.chars().take(ERROR_MESSAGE_CHARACTERS).collect()
}

/// A raised error's type name, code (empty for `SystemExit` or none) and short message; a part that cannot be read is left empty, so the original error and its terminal event survive.
fn raised_cause(py: Python<'_>, error: &PyErr) -> (String, String, String) {
    let error_type: String = error.get_type(py).name().map_or_else(
        |_unreadable| FALLBACK_ERROR_TYPE.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let value: Bound<'_, PyAny> = error.value(py).clone().into_any();
    let readable = |part: &Bound<'_, PyAny>| -> String {
        part.str()
            .map(|text| text.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let (code, message): (String, String) = match error_parts(&value, "") {
        Ok((code, message, _)) => (readable(&code), short_message(&readable(&message))),
        Err(_unreadable) => (String::new(), String::new()),
    };
    if error.is_instance_of::<PySystemExit>(py) {
        return (error_type, String::new(), message);
    }
    (error_type, code, message)
}

/// Dispatch once while publishing canonical invocation lifecycle facts.
fn observed_dispatch<'py>(
    invocation: &Invocation<'py>,
    policy: InvocationPolicy,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = invocation.py();
    if !policy.observed {
        if let Some(session) = &invocation.recall.session {
            session.publish_context(false);
        }
        return dispatch_command(
            &invocation.args,
            invocation.handlers.clone(),
            &invocation.recall,
        );
    }
    let command: String = invocation.command_name();
    let _interrupt: Option<InterruptHandler> = if command == COMPILE_COMMAND_NAME {
        InterruptHandler::install(py)?
    } else {
        None
    };
    drop(take_failure_cause());
    drop(take_cost_status());
    let started: Instant = Instant::now();
    let started_at: SystemTime = SystemTime::now();
    let elapsed = |started: Instant| -> PyResult<Bound<'py, PyAny>> {
        u64::try_from(started.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .into_bound_py_any(py)
    };
    let observability: Bound<'py, CliObservabilityScope> = Bound::new(
        py,
        cli_observability_scope(
            invocation.args.clone().unbind(),
            invocation.project_dir()?.unbind(),
        ),
    )?;
    let started_payload = || -> PyResult<Bound<'py, PyDict>> {
        let payload: Bound<'py, PyDict> = PyDict::new(py);
        payload.set_item("command", &command)?;
        add_invocation_context(invocation, &payload)?;
        Ok(payload)
    };
    let failed_payload = |error: &PyErr| -> PyResult<Bound<'py, PyDict>> {
        let payload: Bound<'py, PyDict> = PyDict::new(py);
        payload.set_item("command", &command)?;
        payload.set_item("duration_ms", elapsed(started)?)?;
        let (error_type, code, message): (String, String, String) = raised_cause(py, error);
        payload.set_item("error_type", error_type)?;
        if !code.is_empty() {
            payload.set_item("error_code", code)?;
        }
        payload.set_item("error_message", message)?;
        if let Some(signal) = interrupting_signal(py, error) {
            payload.set_item("signal_number", signal)?;
            payload.set_item("exit_code", signal_exit_code(signal))?;
        }
        if let Some(status) = take_cost_status() {
            payload.set_item("cost_status", status)?;
        }
        Ok(payload)
    };
    let scope: Bound<'py, PyAny> = observability.clone().into_any();
    let observed: PyResult<Bound<'py, PyAny>> = within(&scope, |dispatcher| {
        let publish = |event: Bound<'py, PyAny>| -> PyResult<()> {
            dispatcher.call_method1("publish_lifecycle", (event,))?;
            Ok(())
        };
        subscribe_recall((&observability, dispatcher), &invocation.recall)?;
        publish(lifecycle_event(
            py,
            "invocation_started",
            started_payload()?,
        )?)?;
        let dispatched: PyResult<Bound<'py, PyAny>> = match dispatch_command(
            &invocation.args,
            invocation.handlers.clone(),
            &invocation.recall,
        ) {
            Ok(_) if terminated() => Err(CommandTerminated::new_err(TERMINATED_MESSAGE)),
            _ if !terminated() && interrupted(py) => Err(PyKeyboardInterrupt::new_err(())),
            dispatched => dispatched,
        };
        match dispatched {
            Ok(exit_code) => {
                let payload: Bound<'py, PyDict> = PyDict::new(py);
                payload.set_item("command", &command)?;
                payload.set_item("duration_ms", elapsed(started)?)?;
                payload.set_item("exit_code", &exit_code)?;
                if let Some(status) = take_cost_status() {
                    payload.set_item("cost_status", status)?;
                }
                let terminal: &str = if exit_code.eq(0)? {
                    "invocation_completed"
                } else {
                    if let Some(cause) = failure_cause() {
                        payload.set_item("error_type", cause.error_type)?;
                        payload.set_item("error_code", cause.error_code)?;
                        payload.set_item("error_message", short_message(&cause.message))?;
                    }
                    "invocation_failed"
                };
                publish(lifecycle_event(py, terminal, payload)?)?;
                Ok(exit_code)
            }
            Err(error) => {
                publish(lifecycle_event(
                    py,
                    "invocation_failed",
                    failed_payload(&error)?,
                )?)?;
                Err(error)
            }
        }
    });
    if let (Err(error), Some(session)) = (&observed, &invocation.recall.session)
        && interrupting_signal(py, error).is_some()
        && !invocation.recall.invocation_events.ended()
    {
        let started: Option<PyResult<Bound<'py, PyDict>>> =
            (!invocation.recall.invocation_events.started()).then(started_payload);
        let recorded: PyResult<()> = started.transpose().and_then(|started| {
            record_interrupted_end(
                py,
                session,
                started.map(|payload| (started_at, payload)),
                failed_payload(error)?,
            )
        });
        drop(recorded);
    }
    observed
}

/// Record the end of an invocation interrupted before its own lifecycle events were all recorded, such as during project discovery, so Recall shows it cancelled instead of running. `started` holds the start event's time and payload when that event was not recorded either.
fn record_interrupted_end(
    py: Python<'_>,
    session: &sqlbuild_recall::writer::models::RecallSession,
    started: Option<(SystemTime, Bound<'_, PyDict>)>,
    failed: Bound<'_, PyDict>,
) -> PyResult<()> {
    if let Some((started_at, payload)) = started {
        let seconds: f64 = started_at
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0.0, |elapsed| elapsed.as_secs_f64());
        let occurred_at: Bound<'_, PyDateTime> =
            PyDateTime::from_timestamp(py, seconds, Some(&PyTzInfo::utc(py)?.to_owned()))?;
        let started: Bound<'_, PyAny> = call_with(
            &host_entry(py, ExecutorHost::CreateLifecycleEvent)?,
            &[
                (
                    "event_type",
                    PyString::new(py, "invocation_started").into_any(),
                ),
                ("payload", payload.into_any()),
                ("occurred_at", occurred_at.into_any()),
            ],
        )?;
        publish_lifecycle_event(py, session, &started)?;
    }
    publish_lifecycle_event(
        py,
        session,
        &lifecycle_event(py, "invocation_failed", failed)?,
    )
}

/// Dispatch once and project every expected failure to its coded error and exit code.
fn handled_dispatch<'py>(invocation: &Invocation<'py>) -> PyResult<Bound<'py, PyAny>> {
    let _ = take_machine_output_written();
    let handled: PyResult<Bound<'py, PyAny>> = report_dispatch(invocation);
    let _ = take_machine_output_written();
    handled
}

/// Dispatch the command and report its failure, writing any machine-readable error document.
fn report_dispatch<'py>(invocation: &Invocation<'py>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = invocation.py();
    let policy: InvocationPolicy = invocation_policy(&invocation.facts);
    report_skill_freshness(invocation, policy)?;
    let dispatched: PyResult<Bound<'py, PyAny>> =
        match (&invocation.refusal, &invocation.recall.configuration_error) {
            (Some(refusal), _) => Err(new_error(
                py,
                ErrorId::CliUser,
                refusal,
                (Some(PLANNER_DEFAULT_CODE), None),
            )),
            (None, Some(message)) => Err(new_error(
                py,
                ErrorId::CliUser,
                message,
                (Some(RECALL_SETTINGS_CODE), None),
            )),
            (None, None) => observed_dispatch(invocation, policy),
        };
    shared_transient_line_coordinator(py)
        .and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))?
        .call_method0("clear_active")?;
    let error: PyErr = match dispatched {
        Ok(exit_code) => return Ok(exit_code),
        Err(error) => error,
    };
    let value: Bound<'py, PyAny> = error.value(py).clone().into_any();
    if error.is_instance_of::<PySystemExit>(py) {
        let code: Bound<'py, PyAny> = native_field(&value, "code")?;
        return if code.is_instance_of::<PyInt>() {
            Ok(code)
        } else {
            exit(py, 1)
        };
    }
    match failure_kind(py, &value)? {
        Some(kind) => report_failure(invocation, value, kind),
        None => Err(error),
    }
}

/// `invocation_context_from_environment()`, or `{}` when the environment context is invalid.
fn external_context(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    match invocation_context(py, None) {
        Ok(context) => Ok(context),
        Err(error)
            if error.is_instance(py, &host_entry(py, ExecutorHost::OutputCaptureInputError)?) =>
        {
            Ok(PyDict::new(py).into_any())
        }
        Err(error) => Err(error),
    }
}

/// The attributes a parse set on its namespace.
fn namespace_of<'py>(args: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    Ok(args.getattr("__dict__")?.cast_into::<PyDict>()?)
}

fn parsed_invocation<'py>(
    argv: &Bound<'py, PyAny>,
    handlers: Option<Bound<'py, PyAny>>,
    identity: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = argv.py();
    let use_color: bool = !argv.contains(NO_COLOR_OPTION)? && stdout_supports_color(py)?;
    let parsed: Bound<'py, PyAny> = parse_cli_invocation(py, argv.extract()?, use_color)?;
    let mut args: Bound<'py, PyAny> = native_field(&parsed, "args")?;
    if args.is_none() {
        let exit_code: Bound<'py, PyAny> = native_field(&parsed, "exit_code")?;
        return if exit_code.is_none() {
            exit(py, 1)
        } else {
            Ok(exit_code)
        };
    }
    let mut namespace: Bound<'py, PyDict> = namespace_of(&args)?;
    let mut argv: Bound<'py, PyAny> = argv.clone();
    let typed: Option<Vec<String>> = match argv.extract() {
        Ok(typed) => Some(typed),
        Err(undecodable) if undecodable.is_instance_of::<pyo3::exceptions::PyUnicodeError>(py) => {
            None
        }
        Err(error) => return Err(error),
    };
    let (inherited, refusal): (Option<Vec<String>>, Option<String>) = match &typed {
        Some(typed) => match inherited_command_argv(&args, typed)? {
            Ok(inherited) => (inherited, None),
            Err(refusal) => (None, Some(refusal)),
        },
        None => (None, None),
    };
    if let Some(inherited) = &inherited {
        argv = PyList::new(py, inherited)?.into_any();
        args = native_field(
            &parse_cli_invocation(py, argv.extract()?, use_color)?,
            "args",
        )?;
        if args.is_none() {
            return exit(py, 1);
        }
        namespace = namespace_of(&args)?;
    }
    let window: bool = matches!((&typed, &inherited), (Some(typed), Some(inherited)) if inherited_window(typed, inherited));
    let given_argv: Option<&Vec<String>> = inherited.as_ref().or(typed.as_ref());
    if let Some(code) = local_group(py, (given_argv, &namespace), handlers.clone())? {
        return exit(py, i64::from(code));
    }
    let run_settings: Option<String> = inherited
        .or(typed)
        .and_then(|command| recorded_run_settings(&command));
    let (given, job_argv) = job_settings_argv(&argv, &namespace)?;
    if let Some(job_argv) = job_argv {
        args = native_field(&parse_cli_invocation(py, job_argv, use_color)?, "args")?;
        if args.is_none() {
            return exit(py, 1);
        }
        namespace = namespace_of(&args)?;
    }
    let command: Option<String> = namespace
        .get_item("command")?
        .map(|value| value.extract::<Option<String>>())
        .transpose()?
        .flatten();
    let location_command: Option<String> = namespace
        .get_item("location_command")?
        .map(|value| value.extract::<Option<String>>())
        .transpose()?
        .flatten();
    if namespace
        .get_item("discover")?
        .is_some_and(|discover| discover.is_truthy().unwrap_or(false))
    {
        let target: Option<String> = namespace
            .get_item("target")?
            .map(|value| value.extract::<Option<String>>())
            .transpose()?
            .flatten();
        set_discovery_source(DiscoverySource::Live(LiveDiscovery {
            target,
            previous: Default::default(),
            rediscover: Rediscover::All,
            keep_last_good: false,
            seed: None,
        }));
    }
    if command.as_deref() == Some("location") && location_command.as_deref() == Some("runtime") {
        return within(&redirect_stdout_to_stderr(py)?, |_| {
            execute_parsed_invocation(args, handlers, identity, (use_color, run_settings, refusal))
        });
    }
    let _adapters: CommandAdapterScope = CommandAdapterScope::open();
    with_given_settings(given, || {
        with_inherited_window(window, || {
            execute_parsed_invocation(args, handlers, identity, (use_color, run_settings, refusal))
        })
    })
}

/// A build naming one job group, alone or narrowed, run member by member as its server run runs it: each member's own command, with its own job settings, told how its upstream members' nodes ended; `None` for any other command.
fn local_group<'py>(
    py: Python<'py>,
    (argv, namespace): (Option<&Vec<String>>, &Bound<'py, PyDict>),
    handlers: Option<Bound<'py, PyAny>>,
) -> PyResult<Option<i32>> {
    let value = |name: &str| -> PyResult<Option<Bound<'py, PyAny>>> {
        Ok(namespace.get_item(name)?.filter(|value| !value.is_none()))
    };
    let texts = |name: &str| -> PyResult<Vec<String>> {
        value(name)?.map_or_else(|| Ok(Vec::new()), |value| value.extract())
    };
    let Some(typed) = argv else {
        return Ok(None);
    };
    let command: Option<String> = value("command")?.map(|name| name.extract()).transpose()?;
    if command.as_deref() != Some(BUILD_COMMAND) {
        return Ok(None);
    }
    let mut select: Vec<String> = texts("select")?;
    select.extend(texts("positional_select")?);
    let project_dir =
        project_path(&value("project_dir")?.unwrap_or_else(|| py.None().into_bound(py)))?;
    let target = value("target")?.unwrap_or_else(|| py.None().into_bound(py));
    let run_member = |member_argv: Vec<String>, member: LocalMemberBuild| -> PyResult<i32> {
        let keys: BTreeSet<String> = member
            .upstream
            .iter()
            .map(|seed| seed.node_key.clone())
            .collect();
        let member_argv = PyList::new(py, member_argv)?.into_any();
        let ran = with_group_upstream(keys, || {
            with_local_member(member, || invoke(py, &member_argv, handlers.clone()))
        });
        match ran {
            Ok(code) => Ok(code.extract::<Option<i32>>()?.unwrap_or(0)),
            Err(error) if error.is_instance_of::<PyException>(py) => {
                write_stderr(py, &format!("{}\n", error.value(py)))?;
                Ok(1)
            }
            Err(error) => Err(error),
        }
    };
    let command = (&typed[..], (&select[..], &texts("exclude")?[..]));
    local_group_build(py, (&project_dir, &target), command, &run_member)
}

/// The JSON object of the run settings `command` gives, for Recall to record, empty for a command without run settings; none for one whose flags only the CLI's own grammar reads, such as `--vars` holding NaN.
fn recorded_run_settings(command: &[String]) -> Option<String> {
    match recorded_settings(command) {
        Ok(settings) => {
            Some(serde_json::Value::from_iter(settings.unwrap_or_default()).to_string())
        }
        Err(_) => None,
    }
}

/// Runtime stream routing must cover extension discovery, invocation scopes and their teardown.
fn execute_parsed_invocation<'py>(
    args: Bound<'py, PyAny>,
    handlers: Option<Bound<'py, PyAny>>,
    identity: &Bound<'py, PyAny>,
    (use_color, run_settings, refusal): (bool, Option<String>, Option<String>),
) -> PyResult<Bound<'py, PyAny>> {
    let py = args.py();
    let facts: CommandFacts = command_facts(&args)?;
    let policy: InvocationPolicy = invocation_policy(&facts);
    let recall: InvocationRecall = if policy.recalled && refusal.is_none() {
        start_invocation_recall(
            py,
            (&args, identity, &facts),
            (env!("CARGO_PKG_VERSION"), run_settings.as_deref()),
        )?
    } else {
        InvocationRecall::default()
    };
    let recall_sink: Bound<'py, PyAny> = match recall.session.clone() {
        Some(session) => Bound::new(
            py,
            RecallLifecycleSink {
                session,
                replacements: Arc::clone(&recall.replacements),
                running_sql: Arc::default(),
                invocation_events: Arc::clone(&recall.invocation_events),
            },
        )?
        .into_any(),
        None => py.None().into_bound(py),
    };
    let closure_recall: InvocationRecall = recall.clone();
    let retained: (Py<PyAny>, Option<Py<PyAny>>) =
        (args.clone().unbind(), handlers.map(Bound::unbind));
    let operation: Bound<'py, PyCFunction> = PyCFunction::new_closure(
        py,
        None,
        None,
        move |call_args: &Bound<'_, PyTuple>,
              _: Option<&Bound<'_, PyDict>>|
              -> PyResult<Py<PyAny>> {
            let py: Python<'_> = call_args.py();
            let invocation = Invocation {
                args: retained.0.bind(py).clone(),
                handlers: retained
                    .1
                    .as_ref()
                    .map(|handlers| handlers.bind(py).clone()),
                use_color,
                facts: facts.clone(),
                recall: closure_recall.clone(),
                refusal: refusal.clone(),
            };
            Ok(handled_dispatch(&invocation)?.unbind())
        },
    )?;
    let evidence_scope: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::AuditEvidenceScope)?,
        &[(
            "mode",
            PyString::new(py, recall.audit_evidence.setting()).into_any(),
        )],
    )?;
    let tags_scope: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::InvocationTagsScope)?,
        &[
            ("args", args.clone()),
            ("target", recall.target.clone().into_bound_py_any(py)?),
            ("external_context", external_context(py)?),
        ],
    )?;
    let dispatched: PyResult<Bound<'py, PyAny>> = within(&tags_scope, |_| {
        within(&evidence_scope, |_| {
            if policy.creates_project {
                call_with(&operation.into_any(), &[])
            } else {
                call_with(
                    &host_entry(py, FacadeHost::DispatchWithComputeLogs)?,
                    &[
                        ("args", args),
                        ("identity", identity.clone()),
                        ("operation", operation.into_any()),
                        ("recall", recall_sink),
                        (
                            "capture",
                            PyBool::new(py, policy.captured).to_owned().into_any(),
                        ),
                    ],
                )
            }
        })
    });
    let dispatched: PyResult<Bound<'py, PyAny>> = dispatched.and_then(|code| {
        if code.is_instance_of::<PyInt>() {
            Ok(code)
        } else {
            Err(pyo3::exceptions::PyRuntimeError::new_err(format!(
                "internal error: the command returned {} instead of an exit code",
                code.get_type().name()?
            )))
        }
    });
    let exit_status: Option<i64> = match &dispatched {
        Ok(code) => Some(code.extract().unwrap_or(1)),
        Err(error) if error.is_instance_of::<PySystemExit>(py) => Some(
            match native_field(&error.value(py).clone().into_any(), "code") {
                Ok(code) if code.is_none() => 0,
                Ok(code) if code.is_instance_of::<PyInt>() => code.extract().unwrap_or(1),
                Ok(_) | Err(_) => 1,
            },
        ),
        Err(_) => None,
    };
    let cause: Option<FailureCause> = take_failure_cause();
    let finished: PyResult<()> =
        finish_invocation_recall(py, &recall, exit_status, env!("CARGO_PKG_VERSION"));
    let worker = recall
        .worker
        .lock()
        .map_err(|_| {
            pyo3::exceptions::PyRuntimeError::new_err("worker completion lock is unavailable")
        })?
        .take();
    if let Some(worker) = worker {
        let failed = match (&dispatched, &finished) {
            (Err(error), _)
                if !error.is_instance_of::<PySystemExit>(py)
                    && !error.is_instance_of::<PyKeyboardInterrupt>(py)
                    && !control_server_lost(py, error) =>
            {
                Some(("The command failed", error))
            }
            (_, Err(error)) => Some(("Recall couldn't record this invocation", error)),
            _ => None,
        };
        if let Some((what, error)) = failed {
            write_stderr(py, &format!("{what}: {}\n", failure_reason(error)))?;
            worker.refuse(&format!("{what}: {}", failure_reason(error)))?;
        } else if let Some(cause) = cause.filter(|_| exit_status.is_some_and(|code| code != 0)) {
            worker.command_failed(&cause.message, cause.help.as_deref())?;
        }
        let code = match &finished {
            Ok(()) => exit_status.unwrap_or(1),
            Err(_) => 1,
        };
        let Some(outcome) = worker.finish(py, i32::try_from(code).unwrap_or(1))? else {
            if let Err(error) = dispatched
                && !control_server_lost(py, &error)
            {
                return Err(error);
            }
            finished?;
            return exit(py, code.max(1));
        };
        write_stderr(
            py,
            &format!("Worker execution completed: {}\n", outcome.as_str()),
        )?;
        collect_deferred_cost_after_finish(py, &worker);
        if !matches!(outcome, RunOutcome::Success | RunOutcome::Warn) {
            dispatched?;
            finished?;
            return exit(py, code.max(1));
        }
    }
    let exit_code: Bound<'py, PyAny> = dispatched?;
    finished?;
    Ok(exit_code)
}

/// `argv` without a leading launch record option, after offering the record it names.
fn offered_launch_record<'py>(argv: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = argv.py();
    let mut first: Option<String> = None;
    if argv.len()? > 0 {
        let item: Bound<'py, PyAny> = argv.get_item(0)?;
        if item.is_instance_of::<PyString>() {
            first = Some(item.extract()?);
        }
    }
    let Some(path) =
        first.and_then(|first| first.strip_prefix(LAUNCH_RECORD_OPTION).map(str::to_owned))
    else {
        offer_launch_record(py, None)?;
        return Ok(argv.clone());
    };
    offer_launch_record(py, Some(imported(py, "pathlib", "Path")?.call1((path,))?))?;
    argv.get_item(pyo3::types::PySlice::new(py, 1, isize::MAX, 1))
}

/// Run the CLI for `argv` (default `sys.argv[1:]`) and return its exit code.
#[pyfunction]
#[pyo3(signature = (argv=None, handlers=None))]
fn run_cli<'py>(
    py: Python<'py>,
    argv: Option<Bound<'py, PyAny>>,
    handlers: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let argv: Bound<'py, PyAny> = match argv {
        Some(argv) => PyList::new(py, argv.try_iter()?.collect::<PyResult<Vec<_>>>()?)?.into_any(),
        None => py
            .import("sys")?
            .getattr("argv")?
            .get_item(pyo3::types::PySlice::new(py, 1, isize::MAX, 1))?,
    };
    let argv: Bound<'py, PyAny> = offered_launch_record(&argv)?;
    let mut termination: TerminationHandler = handle_sigterm(py)?;
    let ran: PyResult<Bound<'py, PyAny>> = invoke(py, &argv, handlers);
    if termination.settle(py) {
        drop(ran);
        return terminated_exit(py).into_bound_py_any(py);
    }
    ran
}

/// Run one parsed `argv` inside its invocation, external-context and diagnostics scopes.
fn invoke<'py>(
    py: Python<'py>,
    argv: &Bound<'py, PyAny>,
    handlers: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let external: Bound<'py, PyAny> = external_context(py)?;
    let invocation_scope: Bound<'py, PyAny> =
        host_entry(py, ExecutorHost::InvocationScope)?.call0()?;
    within(&invocation_scope, |identity| {
        let external_scope: Bound<'py, PyAny> = call_with(
            &host_entry(py, ExecutorHost::InvocationExternalContextScope)?,
            &[("external_context", external.clone())],
        )?;
        within(&external_scope, |_| {
            let diagnostics: Bound<'py, PyAny> = call_with(
                &host_entry(py, ExecutorHost::DiagnosticsContext)?,
                &[(
                    "sqlbuild_invocation_id",
                    native_field(identity, "invocation_id")?,
                )],
            )?;
            within(&diagnostics, |_| {
                parsed_invocation(argv, handlers.clone(), identity)
            })
        })
    })
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(run_cli, module)?])?;
    Ok(())
}
