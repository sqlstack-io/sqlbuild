//! Execute only the API's frozen request after compiling and verifying the unmodified baseline.

use sqlbuild_core::process_environment::constants::ENV_FILE_ERROR_VARIABLE;
use sqlbuild_core::process_environment::main::env_file_read_line::env_file_read_line;
use sqlbuild_core::process_environment::main::environment_var_os::environment_var_os;
use sqlbuild_python_compile::provider_check::main::key_secret_blocks::key_secret_blocks;
use sqlbuild_python_compile::provider_check::main::missing_secret_failures::missing_secret_failures;
use sqlbuild_python_compile::provider_check::main::secret_block_error::secret_block_error;
use sqlbuild_python_compile::provider_check::models::SecretBlock;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use dagnet_cli::dispatch::models::Dispatch;
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyBool, PyString};
use sqlbuild_cli::dispatch::main::command_dispatch::command_dispatch;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_orchestration::runs::main::requests::applied_build_settings::applied_build_settings;
use sqlbuild_orchestration::runs::models::{RunChange, RunCommand, RunOutcome, RunRequest};
use sqlbuild_orchestration::snapshots::main::reads::node_hashes::node_hashes;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;

use crate::bindings::_helpers::audit_command::command::run_audit;
use crate::bindings::_helpers::build_command::command::run_build;
use crate::bindings::_helpers::cli::argv::parse_cli_invocation;
use crate::bindings::_helpers::cli::dispatch::Invocation;
use crate::bindings::_helpers::cli::dispatch::command_facts;
use crate::bindings::_helpers::cli::dispatch::warehouse_scope;
use crate::bindings::_helpers::clone::clone_command::run_clone;
use crate::bindings::_helpers::command_runtime::warehouses::WarehouseInputs;
use crate::bindings::_helpers::command_runtime::warehouses::defines_warehouse_name;
use crate::bindings::_helpers::compile_driver::rules_at_load::RulesAtLoadScope;
use crate::bindings::_helpers::cost_report::deferred::collect_deferred_cost_after_finish;
use crate::bindings::_helpers::freshness::freshness_command::run_freshness_command;
use crate::bindings::_helpers::janitor::janitor_command::run_janitor;
use crate::bindings::_helpers::location_command::command::compile_snapshot;
use crate::bindings::_helpers::location_command::constants::COMMAND_IMPLEMENTATIONS;
use crate::bindings::_helpers::query_command::project::ProjectAdapter;
use crate::bindings::_helpers::seed_command::command::run_seed;
use crate::bindings::_helpers::sql_test_command::test_command::run_test;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::host_entry::host_entry as entry;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_output::recall::main::write_stderr::write_stderr;
use sqlbuild_python_output::recall::models::InvocationRecall;
use sqlbuild_python_output::result_output::main::results::discard_reports::discard_reports;
use sqlbuild_python_planner::planner_phases::main::outputs::with_group_upstream::with_group_upstream;
use sqlbuild_python_project::compiled_project::constants::SQL_TEST_KEY_PREFIX;
use sqlbuild_python_project::compiled_views::main::project::sql_tests::sql_tests;
use sqlbuild_python_project::job_settings::main::frozen_pins::frozen_pins;
use sqlbuild_python_project::job_settings::main::frozen_run_flags::frozen_run_flags;
use sqlbuild_python_project::job_settings::main::frozen_selectors::frozen_selectors;
use sqlbuild_python_project::job_settings::main::with_frozen_job::with_frozen_job;
use sqlbuild_python_project::job_settings::main::with_given_settings::with_given_settings;
use sqlbuild_python_project::job_settings::main::within_pinned_build::within_pinned_build;
use sqlbuild_python_project::job_settings::models::{FrozenJob, FrozenRunFlags, PinnedBuild};
use sqlbuild_python_project::planner_selection::main::with_frozen_selection::with_frozen_selection;
use sqlbuild_python_project::project_snapshot::main::attached_nodes::attached_nodes;
use sqlbuild_python_project::project_snapshot::main::control_server_lost::control_server_lost;
use sqlbuild_python_project::project_snapshot::main::published_upstream::published_upstream;
use sqlbuild_python_project::project_snapshot::models::NativeOrchestrationSnapshot;
use sqlbuild_python_project::project_snapshot::models::NativeOrchestrationWorker;
use sqlbuild_python_project::project_snapshot::models::WorkerBuild;
use sqlbuild_python_project::project_snapshot::types::NodeKeys;

/// Each compiled SQL test with the nodes a failure of it blocks in a build: its expected, assertion and reference models, as the scheduler's `scope_deps` names them, and the functions a direct test checks, keyed `udf:` or `table_fn:` like the snapshot.
pub(super) fn blocked_nodes(project: &Bound<'_, PyAny>) -> PyResult<NodeKeys> {
    let mut blocked: NodeKeys = BTreeMap::new();
    for test in sql_tests(project)?.try_iter()? {
        let test = test?;
        let name: String = field(&field(&test, "key")?, "name")?.extract()?;
        let models: Vec<String> = field(&test, "target_model_names")?.extract()?;
        let mut keys: Vec<String> = models
            .into_iter()
            .map(|model| format!("model:{model}"))
            .collect();
        for resource in field(&test, "tested_resources")?.try_iter()? {
            let resource = resource?;
            let kind: String = field(&resource, "kind")?.str()?.extract()?;
            let name: String = field(&resource, "name")?.extract()?;
            keys.push(format!("{kind}:{name}"));
        }
        blocked.insert(format!("{SQL_TEST_KEY_PREFIX}{name}"), keys);
    }
    Ok(blocked)
}

/// A job's build, an ad-hoc build's pinned jobs, and the settings an ad-hoc run's person gave.
type FrozenScope = (Option<FrozenJob>, Option<PinnedBuild>, BTreeSet<String>);

/// The frozen command's request, warehouse scope and, for a job's build, the frozen job it names or the jobs an ad-hoc build pins. A build excludes the functions its nodes call that its run did not freeze, given each snapshot node's direct upstream keys.
fn command_request<'py>(
    py: Python<'py>,
    (discovered, upstream): (&Bound<'py, PyAny>, &BTreeMap<String, Vec<String>>),
    arguments: &KeywordArguments<'py>,
    (worker, compiled): (&Bound<'py, NativeOrchestrationWorker>, &Bound<'py, PyAny>),
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>, FrozenScope)> {
    let execution = worker.get().execution(py)?;
    let written: Option<(Vec<String>, Vec<String>)> = execution.job_select.map(|select| {
        let tokens = |text: &str| text.split_whitespace().map(str::to_owned).collect();
        (
            tokens(&select),
            tokens(execution.job_exclude.as_deref().unwrap_or_default()),
        )
    });
    let frozen = execution.claim.request;
    let FrozenRunFlags {
        settings,
        flags,
        job_build,
    } = frozen_run_flags(&frozen, &arguments.value("project_dir")?)?;
    let command: RunCommand = frozen.command;
    let pinned = frozen_pins(
        &arguments.value("project_dir")?,
        &frozen,
        &settings,
        upstream,
    )?;
    let mut argv: Vec<Bound<'py, PyString>> = std::iter::once(command.as_str().to_owned())
        .chain(flags)
        .chain(pinned.iter().flat_map(|pinned| pinned.flags.clone()))
        .map(|argument| PyString::new(py, &argument))
        .collect();
    let (target_flag, machine_output): (&str, &[&str]) = match command {
        RunCommand::Clone => ("--to", &[]),
        _ => ("--target", &["--json"]),
    };
    argv.extend([
        PyString::new(py, "--project-dir"),
        arguments.value("project_dir")?.str()?,
        PyString::new(py, target_flag),
        PyString::new(py, &frozen.target),
        PyString::new(py, "--no-color"),
    ]);
    argv.extend(machine_output.iter().map(|flag| PyString::new(py, flag)));
    let selection = frozen_selectors(&frozen, upstream)?;
    let flags = selection.ad_hoc_flags(job_build.is_none(), pinned.as_ref());
    argv.extend(flags.iter().map(|flag| PyString::new(py, flag)));
    let parsed = parse_cli_invocation(py, argv, false)?;
    let args = field(&parsed, "args")?;
    if args.is_none() {
        return Err(PyValueError::new_err("invalid frozen command settings"));
    }
    let Dispatch::Run(route, None) = command_dispatch(&command_facts(&args)?) else {
        return Err(PyValueError::new_err(
            "frozen settings must dispatch the frozen command",
        ));
    };
    if !COMMAND_IMPLEMENTATIONS.contains(&(command, route.implementation)) {
        return Err(PyValueError::new_err(
            "frozen settings must dispatch the frozen command",
        ));
    }
    let mut request = Invocation::new(&args)?.value(route.arguments[0].source)?;
    let (name, inherited): (&str, bool) = (frozen.command_name(), frozen.inherits_window());
    request = match command {
        RunCommand::Build => replaced(
            &request,
            &[
                ("discovered_inputs", discovered.clone()),
                ("compiled_project", compiled.clone()),
                ("command_name", PyString::new(py, name).into_any()),
                (
                    "inherited_window",
                    PyBool::new(py, inherited).to_owned().into_any(),
                ),
            ],
        )?,
        RunCommand::Clone | RunCommand::Janitor => {
            replaced(&request, &[("discovered_inputs", discovered.clone())])?
        }
        _ => request,
    };
    let given: BTreeSet<String> = settings.keys().cloned().collect();
    let frozen_job: Option<FrozenJob> = job_build.map(|job| FrozenJob {
        job,
        selectors: selection.selectors,
        exclude: selection.exclude,
        settings,
        written,
    });
    Ok((
        request,
        warehouse_scope(&args)?,
        (frozen_job, pinned, given),
    ))
}

/// Run the frozen command from the verified inputs, reporting its progress and outcomes to `worker`.
fn run_command<'py>(
    py: Python<'py>,
    worker: &Arc<WorkerBuild>,
    (request, discovered): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<i32> {
    let verified = Some((Arc::clone(worker), discovered));
    let code = match worker.command() {
        RunCommand::Build => run_build(py, request, Some(Arc::clone(worker))),
        RunCommand::Test => run_test(py, request, verified),
        RunCommand::Seed => run_seed(py, request, verified),
        RunCommand::Audit => run_audit(py, request, verified),
        RunCommand::Freshness => run_freshness_command(py, request, verified),
        RunCommand::Clone => {
            worker.wait_for_write_set(py)?;
            run_clone(py, request, Some(Arc::clone(worker)))
        }
        RunCommand::Janitor => {
            worker.wait_for_write_set(py)?;
            run_janitor(py, request, Some(worker))
        }
    }?;
    worker.command_returned(code)?;
    Ok(code)
}

/// Why a person's run's `--warehouse` is refused: it names no warehouse the target defines. Published jobs keep their authored warehouse.
fn unconfigured_warehouse(
    discovered: &Bound<'_, PyAny>,
    frozen: &RunRequest,
) -> PyResult<Option<&'static str>> {
    if !frozen.person_build() {
        return Ok(None);
    }
    let Some(warehouse) = frozen.settings.get("warehouse") else {
        return Ok(None);
    };
    let warehouse: &str = warehouse
        .as_str()
        .ok_or_else(|| PyValueError::new_err("frozen run warehouse must be text"))?;
    let selected_target: Bound<'_, PyAny> =
        PyString::new(discovered.py(), &frozen.target).into_any();
    let inputs = WarehouseInputs {
        discovered_inputs: discovered,
        selected_target: &selected_target,
    };
    if defines_warehouse_name(inputs, warehouse)? {
        return Ok(None);
    }
    Ok(Some(
        "the requested warehouse is not configured for this target on this location; \
         no warehouse statement ran",
    ))
}

/// The heartbeat is native; only driver cancellation crosses the executor host boundary.
fn run_cancellable<'py>(
    py: Python<'py>,
    worker: &Arc<WorkerBuild>,
    command: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<i32> {
    let state = Arc::clone(worker);
    let (stop, stopping) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("sqb-worker-cancel".into())
        .spawn(move || {
            while matches!(
                stopping.recv_timeout(Duration::from_millis(100)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = Python::attach(|py| -> PyResult<()> {
                    if state.worker.bind(py).get().cancel_requested(py) {
                        call_with(&entry(py, ExecutorHost::CancelRunningStatements)?, &[])?;
                    }
                    Ok(())
                });
            }
        })
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
    let result = run_command(py, worker, command);
    drop(stop);
    py.detach(|| thread.join())
        .map_err(|_| PyRuntimeError::new_err("worker cancellation thread failed"))?;
    result
}

/// Compile the verified project again with the variables a person's run applies, its jobs' merged under its own, and record its nodes' hashes on the run.
fn record_compiled_vars<'py>(
    py: Python<'py>,
    (owner, frozen): (&Bound<'py, NativeOrchestrationWorker>, &RunRequest),
    (arguments, input, project): (&KeywordArguments<'py>, &SnapshotInput, &ProjectAdapter<'py>),
) -> PyResult<()> {
    let settings = applied_build_settings(frozen);
    let Some(vars) = settings
        .get("vars")
        .filter(|_| frozen.person_build() && frozen.settings.contains_key("vars"))
    else {
        return Ok(());
    };
    write_stderr(py, "Compiling with the run's variables...\n")?;
    let vars = json_value_to_python(py, vars)?;
    let (compiled, _, _) = compile_snapshot(arguments, (input, project), Some(&vars))?;
    let node_hashes: BTreeMap<String, String> = node_hashes(&compiled.input)
        .map_err(|error| PyValueError::new_err(error.to_string()))?
        .into_iter()
        .filter(|(key, _)| frozen.selection.contains(key) || frozen.write_set.contains(key))
        .collect();
    owner
        .get()
        .change(py, "compiled", RunChange::Compiled { node_hashes })
}

pub(super) fn execute_worker<'py>(
    py: Python<'py>,
    ((snapshot, compiled), project, blocked): (
        (&NativeOrchestrationSnapshot, &Bound<'py, PyAny>),
        ProjectAdapter<'py>,
        NodeKeys,
    ),
    (arguments, input): (&KeywordArguments<'py>, &SnapshotInput),
    (bearer, identity, recall): (&str, (String, String), Option<&InvocationRecall>),
) -> PyResult<i32> {
    let discovered = project.discovered.clone();
    write_stderr(py, "Verifying frozen run inputs...\n")?;
    if let Some(line) = env_file_read_line() {
        write_stderr(py, &line)?;
    }
    let owner = Bound::new(
        py,
        NativeOrchestrationWorker::start(
            snapshot,
            py,
            (&arguments.value("server_url")?.extract::<String>()?, bearer),
            identity,
        )
        .map_err(|error| PyValueError::new_err(error.to_string()))?,
    )?;
    let upstream: BTreeMap<String, Vec<String>> = published_upstream(&snapshot.input.nodes);
    let worker = WorkerBuild::new(&owner, (attached_nodes(&snapshot.input.nodes), blocked))?;
    if let Some(recall) = recall {
        *recall
            .worker
            .lock()
            .map_err(|_| PyRuntimeError::new_err("worker completion lock is unavailable"))? =
            Some(Arc::clone(&worker));
    }
    let result = with_frozen_selection(|| {
        if let Some(message) = environment_var_os(ENV_FILE_ERROR_VARIABLE) {
            let reason: String =
                format!("Couldn't run: {}; nothing ran", message.to_string_lossy());
            worker.refuse_unplanned(py, snapshot, &reason)?;
            write_stderr(py, &format!("{reason}\n"))?;
            return Err(PyValueError::new_err(reason));
        }
        if !worker.has_work() {
            write_stderr(
                py,
                "Run inputs verified. All selected nodes are blocked by upstream failures.\n",
            )?;
            worker.command_returned(0)?;
            return Ok(0);
        }
        let frozen = owner.get().execution(py)?.claim.request;
        if let Some(reason) = unconfigured_warehouse(&discovered, &frozen)? {
            worker.refuse_unplanned(py, snapshot, reason)?;
            write_stderr(py, &format!("Run refused: {reason}\n"))?;
            return Err(PyValueError::new_err(reason));
        }
        let project_dir: PathBuf = arguments.value("project_dir")?.extract()?;
        let selected: BTreeSet<String> = frozen.selection.iter().cloned().collect();
        let blocks: Vec<SecretBlock> =
            key_secret_blocks((&discovered, &field(compiled, "project")?), &selected)?;
        if !blocks.is_empty() {
            let (failures, reason) = missing_secret_failures(&blocks, &project_dir);
            worker.fail_missing_secrets(py, (snapshot, &failures), &reason)?;
            let error: PyErr = secret_block_error(py, &blocks, &project_dir);
            write_stderr(py, &format!("{}\n", error.value(py)))?;
            return Err(error);
        }
        worker.record_warehouse_user(py, (&project.adapter, &discovered), &project_dir)?;
        record_compiled_vars(py, (&owner, &frozen), (arguments, input, &project))?;
        let (request, scope, frozen_job) =
            command_request(py, (&discovered, &upstream), arguments, (&owner, compiled))?;
        write_stderr(py, "Run inputs verified. Executing frozen selection...\n")?;
        let _rules = RulesAtLoadScope::enter();
        let _reports = discard_reports();
        let directory: (PathBuf, Option<String>) = (project_dir, Some(frozen.target.clone()));
        let command = worker.command();
        let tags = [
            ("command", PyString::new(py, command.as_str()).into_any()),
            ("target", PyString::new(py, &frozen.target).into_any()),
            ("untagged_listener", worker.untagged_listener(py)?),
        ];
        let command_tags = call_with(&entry(py, ExecutorHost::InvocationTagsScope)?, &tags)?;
        with_group_upstream(worker.seeded_keys(), || {
            within(&command_tags, |_| {
                within(&scope, |_| match frozen_job {
                    (Some(frozen_job), _, _) => with_frozen_job(directory, frozen_job, || {
                        run_cancellable(py, &worker, (&request, &discovered))
                    }),
                    (None, Some(pinned), _) => within_pinned_build(&pinned, || {
                        run_cancellable(py, &worker, (&request, &discovered))
                    }),
                    (None, None, given) => with_given_settings(given, || {
                        run_cancellable(py, &worker, (&request, &discovered))
                    }),
                })
            })
        })
    });
    let code = result.as_ref().copied().unwrap_or(1);
    let outcome = if recall.is_some() {
        worker.outcome(py, code)?
    } else {
        let Some(outcome) = worker.finish(py, code)? else {
            return match result {
                Err(error) if !control_server_lost(py, &error) => Err(error),
                _ => Ok(code.max(1)),
            };
        };
        collect_deferred_cost_after_finish(py, &worker);
        outcome
    };
    result.map(|code| {
        if matches!(outcome, RunOutcome::Success | RunOutcome::Warn) {
            code
        } else {
            code.max(1)
        }
    })
}
