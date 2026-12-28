//! Compile in the location interpreter and publish data through its scoped HTTP credential.

use sqlbuild_orchestration::platform::main::health::missing_provider_secrets::missing_provider_secrets;
use sqlbuild_orchestration::platform::models::{MissingProviderSecrets, PublishedGeneration};
use sqlbuild_python_front::discovery::main::sources::target_allowed_missing_secrets::target_allowed_missing_secrets;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use dagnet_control::scheduler::models::Schedule;
use dagnet_server::dev_events::models::{DevPhase, DevStepState};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_cli::snapshot_files::main::location_database_files::location_database_files;
use sqlbuild_cli::snapshot_files::main::published_file_stamps::published_file_stamps;
use sqlbuild_cli::snapshot_files::main::without_location_databases::without_location_databases;
use sqlbuild_cli::snapshot_files::main::write_snapshot_files::write_snapshot_files;
use sqlbuild_core::git_revisions::main::head_commit::head_commit;
use sqlbuild_orchestration::declarations::models::TriggerDeclaration;
use sqlbuild_orchestration::dev_events::main::compile_summary::compile_summary;
use sqlbuild_orchestration::dev_events::main::emit_dev_steps::emit_dev_steps;
use sqlbuild_orchestration::platform::constants::PUBLISH_PROGRESS_KEY;
use sqlbuild_orchestration::platform::models::LocationRuleFailure;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use sqlbuild_orchestration::warehouse_metadata::models::WarehouseStateLocation;
use sqlbuild_python_compile::compile_driver::main::setup::checked_contracts::checked_contracts;
use sqlbuild_python_compile::provider_check::main::key_secret_blocks::key_secret_blocks;

use crate::bindings::_helpers::location_command::constants::EXECUTE_ACTION;
use crate::bindings::_helpers::location_command::constants::PUBLISH_ACTION;
use crate::bindings::_helpers::location_command::load_rules::load_rules;
use crate::bindings::_helpers::location_command::models::ByteCounter;
use crate::bindings::_helpers::location_command::runtime::run_runtime;
use crate::bindings::_helpers::location_command::snapshot::build_orchestration_snapshot;
use crate::bindings::_helpers::location_command::snapshot::orchestration_snapshot;
use crate::bindings::_helpers::location_command::snapshot_connection::{
    add_connection, target_database_files,
};
use crate::bindings::_helpers::location_command::types::PublishedLocation;
use crate::bindings::_helpers::location_command::worker::blocked_nodes;
use crate::bindings::_helpers::location_command::worker::execute_worker;
use crate::bindings::_helpers::query_command::project::ProjectAdapter;
use crate::bindings::_helpers::query_command::project::ProjectInputs;
use crate::bindings::_helpers::query_command::project::project_adapter;
use dagnet_python::bindings::models::KeywordArguments;
use sqlbuild_orchestration::discovered_sets::models::DiscoveryPublishRequest;
use sqlbuild_python_base::native_host::main::write_console::write_console;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_compile::compile_driver::main::setup::project_target_settings::project_target_settings;
use sqlbuild_python_compile::compile_driver::main::setup::target_compiled_phase::target_compiled_phase;
use sqlbuild_python_front::discovered_sets::main::discover_for_publication::discover_for_publication;
use sqlbuild_python_front::discovered_sets::main::set_discovery_source::set_discovery_source;
use sqlbuild_python_front::discovered_sets::main::with_set_retries::with_set_retries;
use sqlbuild_python_front::discovered_sets::models::DiscoverySource;
use sqlbuild_python_output::recall::main::write_stderr::write_stderr;
use sqlbuild_python_output::recall::models::InvocationRecall;
use sqlbuild_python_project::compiled_views::models::NativeProjectView;
use sqlbuild_python_project::project_snapshot::main::saved_discovered_sets::saved_discovered_sets;
use sqlbuild_python_project::project_snapshot::models::NativeOrchestrationSnapshot;
use sqlbuild_python_project::project_snapshot::types::NodeKeys;

fn status(py: Python<'_>, message: &str) -> PyResult<()> {
    write_stderr(py, &format!("{message}\n"))
}

/// The snapshot's uncompressed size as JSON, in MiB, counted without holding a copy.
fn snapshot_mib(input: &SnapshotInput) -> PyResult<f64> {
    let mut counter = ByteCounter::default();
    serde_json::to_writer(&mut counter, input)
        .map_err(|error| PyRuntimeError::new_err(error.to_string()))?;
    Ok(counter.0 as f64 / (1024.0 * 1024.0))
}

/// Tell the location reading this runtime that `generation` compiled and is being sent, so it can report the publication.
fn announce_publishing(generation: i64) -> PyResult<()> {
    let mut stdout = std::io::stdout().lock();
    writeln!(
        stdout,
        "{}",
        serde_json::json!({PUBLISH_PROGRESS_KEY: {"generation": generation}})
    )?;
    Ok(stdout.flush()?)
}

/// Tell a `sqb dev` parent that each phase reached its state; silent outside `sqb dev`.
fn steps(
    py: Python<'_>,
    steps: &[(DevPhase, DevStepState)],
    detail: Option<String>,
) -> PyResult<()> {
    Ok(py.detach(|| emit_dev_steps(steps, detail))?)
}

/// Git is optional in deployed images; absent metadata is not fabricated from the last publication.
fn metadata(
    py: Python<'_>,
    arguments: &KeywordArguments<'_>,
    directory: &Path,
) -> PyResult<SnapshotInput> {
    let location: String = arguments.value("location_id")?.extract()?;
    let location_id = location
        .parse()
        .map_err(|_| PyValueError::new_err("location ID must be a UUID"))?;
    let target: String = arguments.value("selected_target")?.extract()?;
    let action = arguments.value("action")?.extract::<Option<String>>()?;
    let generation = arguments
        .value("generation")?
        .extract::<Option<i64>>()?
        .or_else(|| (action.as_deref() == Some(EXECUTE_ACTION)).then_some(1))
        .ok_or_else(|| PyValueError::new_err("publish requires --generation"))?;
    if target.trim().is_empty() || generation < 1 {
        return Err(PyValueError::new_err(
            "target must not be blank and generation must be positive",
        ));
    }
    let (git_revision, git_dirty, git_author) = py.detach(|| -> PyResult<_> {
        let revision = head_commit(directory);
        let mut dirty = false;
        let mut author = None;
        if revision.is_some() {
            for (is_dirty, options) in [
                (false, vec!["log", "-1", "--format=%an", "HEAD"]),
                (
                    true,
                    vec!["status", "--porcelain", "--untracked-files=normal"],
                ),
            ] {
                let output = Command::new("git")
                    .current_dir(directory)
                    .args(options)
                    .stdin(Stdio::null())
                    .output()?;
                if !output.status.success() {
                    return Err(PyRuntimeError::new_err(
                        "could not read location Git metadata",
                    ));
                }
                let text = String::from_utf8_lossy(&output.stdout);
                if is_dirty {
                    dirty = !text.trim().is_empty();
                } else {
                    author = Some(text.trim().to_owned());
                }
            }
        }
        Ok((revision, dirty, author))
    })?;
    Ok(SnapshotInput {
        location_id,
        target,
        generation,
        git_revision,
        git_dirty,
        git_author,
        image_id: arguments.value("image_id")?.extract()?,
        environment_hash: String::new(),
        sqb_version: String::new(),
        nodes: Default::default(),
        documents: Default::default(),
    })
}

/// A compiled snapshot, its blocked nodes and the compile's `CompiledProjectPhaseResult`.
type CompiledSnapshot<'py> = (NativeOrchestrationSnapshot, NodeKeys, Bound<'py, PyAny>);

fn compile_location<'py>(
    py: Python<'py>,
    arguments: &KeywordArguments<'py>,
    input: &SnapshotInput,
) -> PyResult<(CompiledSnapshot<'py>, ProjectAdapter<'py>)> {
    status(py, "Discovering location project...")?;
    steps(py, &[(DevPhase::Discover, DevStepState::Started)], None)?;
    let project = project_adapter(
        py,
        Some(arguments.value("project_dir")?),
        ProjectInputs::DiscoveredDeferringSecrets,
    )?;
    status(py, "Location project discovered. Compiling snapshot...")?;
    let discovered = [
        (DevPhase::Discover, DevStepState::Finished),
        (DevPhase::Compile, DevStepState::Started),
    ];
    steps(py, &discovered, None)?;
    let compiled = compile_snapshot(arguments, (input, &project), None)?;
    status(py, "Location snapshot compiled.")?;
    let finished = [(DevPhase::Compile, DevStepState::Finished)];
    steps(py, &finished, Some(compile_summary(&compiled.0.input)))?;
    Ok((compiled, project))
}

/// Compile the discovered project into a snapshot, with a run's variables when it carries them.
pub(super) fn compile_snapshot<'py>(
    arguments: &KeywordArguments<'py>,
    (input, project): (&SnapshotInput, &ProjectAdapter<'py>),
    vars: Option<&Bound<'py, PyAny>>,
) -> PyResult<CompiledSnapshot<'py>> {
    let ProjectAdapter {
        project_dir,
        discovered,
        adapter,
    } = project;
    let compiled = target_compiled_phase(
        (discovered, adapter),
        &arguments.value("selected_target")?,
        vars,
    )?;
    let project = field(&compiled, "project")?;
    let view = project.cast::<NativeProjectView>()?.borrow();
    let snapshot = orchestration_snapshot(
        view,
        &serde_json::to_string(input).map_err(|error| PyValueError::new_err(error.to_string()))?,
        project_dir.extract()?,
        (
            discovered.clone(),
            !arguments
                .value("action")?
                .extract::<Option<String>>()?
                .is_some_and(|action| action == EXECUTE_ACTION),
        ),
    )?;
    let blocked = blocked_nodes(&project)?;
    Ok((snapshot, blocked, compiled))
}

pub(super) fn location_arguments<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<KeywordArguments<'py>> {
    KeywordArguments::read(
        py,
        "run_location_command",
        options,
        (
            &[
                "project_dir",
                "location_id",
                "selected_target",
                "generation",
                "server_url",
            ],
            &["image_id", "action", "run_id", "claim_id"],
        ),
    )
}

/// Where the server reads the target's own tables, such as cost history, unless the build refuses them, and loaders' results.
fn own_tables_locations<'py>(
    project: &ProjectAdapter<'py>,
    compiled: &Bound<'py, PyAny>,
) -> PyResult<Vec<WarehouseStateLocation>> {
    Ok(project_target_settings(
        &project.discovered,
        &field(compiled, "project")?,
        (&field(compiled, "connection_config")?, &project.adapter),
    )?
    .state_places(&project.adapter)?
    .into_iter()
    .map(|(database, schema)| WarehouseStateLocation { database, schema })
    .collect())
}

/// Whether two locations name one schema regardless of case, an unnamed database being the target's.
fn same_schema(
    left: &WarehouseStateLocation,
    right: &WarehouseStateLocation,
    target_database: Option<&str>,
) -> bool {
    let database = |location: &WarehouseStateLocation| {
        location
            .database
            .as_deref()
            .or(target_database)
            .map(str::to_ascii_lowercase)
    };
    left.schema.eq_ignore_ascii_case(&right.schema) && database(left) == database(right)
}

pub(super) fn checked_snapshot<'py>(
    py: Python<'py>,
    arguments: &KeywordArguments<'py>,
) -> PyResult<Result<(CompiledSnapshot<'py>, ProjectAdapter<'py>), LocationRuleFailure>> {
    let directory = arguments
        .value("project_dir")?
        .extract::<std::path::PathBuf>()?;
    let input = metadata(py, arguments, &directory)?;
    let ((mut snapshot, blocked, compiled), project) = compile_location(py, arguments, &input)?;
    checked_contracts(
        &field(&compiled, "project")?,
        &project.adapter,
        (
            &new_record_with(
                py,
                RecordId::CompilePipelineOptions,
                &[("selected_target", arguments.value("selected_target")?)],
            )?,
            &py.None().into_bound(py),
        ),
    )?;
    if let Some(failure) = load_rules(py, arguments, (&project, &compiled))? {
        return Ok(Err(failure));
    }
    snapshot.input = add_connection(
        snapshot.input,
        (&project, &arguments.value("selected_target")?),
    )?;
    Ok(Ok(((snapshot, blocked, compiled), project)))
}

pub(super) fn publish_location<'py>(
    py: Python<'py>,
    (arguments, announce): (&KeywordArguments<'py>, bool),
) -> PyResult<Result<PublishedLocation<'py>, LocationRuleFailure>> {
    if arguments
        .value("action")?
        .extract::<Option<String>>()?
        .is_some_and(|action| action != PUBLISH_ACTION)
    {
        return Err(PyValueError::new_err(
            "location serve must run through the native sqb executable",
        ));
    }
    let bearer = std::env::var("SQLBUILD_LOCATION_TOKEN").map_err(|_| {
        PyValueError::new_err("SQLBUILD_LOCATION_TOKEN must contain a UTF-8 location credential")
    })?;
    if bearer.trim().is_empty() {
        return Err(PyValueError::new_err(
            "SQLBUILD_LOCATION_TOKEN must not be blank",
        ));
    }
    let ((snapshot, _, compiled), project) = match checked_snapshot(py, arguments)? {
        Ok(checked) => checked,
        Err(failure) => return Ok(Err(failure)),
    };
    let input = &snapshot.input;
    let database_files: Vec<String> =
        target_database_files(&project, &arguments.value("selected_target")?)?;
    let locations = state_locations(&snapshot, &project, &compiled)?;
    let triggers: BTreeMap<String, TriggerDeclaration> = serde_json::from_value(
        snapshot
            .input
            .documents
            .get("triggers")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
    )
    .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let refresh_at = triggers
        .values()
        .filter_map(|trigger| match trigger {
            TriggerDeclaration::Schedule(trigger) => match &trigger.schedule {
                Schedule::Calendar { refresh_at, .. } => Some(*refresh_at),
                Schedule::Cron { .. } => None,
            },
            TriggerDeclaration::Sensor(_) => None,
        })
        .min();
    let allowed: Vec<String> = target_allowed_missing_secrets(
        &field(&project.discovered, "project_config")?,
        arguments
            .value("selected_target")?
            .extract::<Option<String>>()?
            .as_deref(),
    )?;
    let missing_secrets: Vec<MissingProviderSecrets> = snapshot
        .input
        .documents
        .get("providers")
        .map(|providers| missing_provider_secrets(providers, &allowed))
        .unwrap_or_default();
    let mut secrets_needed_by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if missing_secrets.iter().any(|provider| !provider.allowed) {
        let published: BTreeSet<String> = snapshot.input.nodes.keys().cloned().collect();
        let project_view: Bound<'py, PyAny> = field(&compiled, "project")?;
        for block in key_secret_blocks((&project.discovered, &project_view), &published)? {
            secrets_needed_by.insert(
                block.provider,
                block.users.into_iter().chain(block.readers).collect(),
            );
        }
    }
    status(
        py,
        &format!(
            "Publishing location snapshot: {} nodes, {:.1} MiB uncompressed...",
            snapshot.input.nodes.len(),
            py.detach(|| snapshot_mib(&snapshot.input))?
        ),
    )?;
    steps(py, &[(DevPhase::Publish, DevStepState::Started)], None)?;
    if announce {
        announce_publishing(input.generation)?;
    }
    let sending = std::time::Instant::now();
    let record = snapshot.publication(
            py,
            &arguments.value("server_url")?.extract::<String>()?,
            &bearer,
        )?.map_err(|error| {
            let message = if let dagnet_api::api::errors::ClientError::Transport(transport) = &error {
                let cause = if transport.is_timeout() { " (the server did not answer in time)" } else { "" };
                format!("Publication outcome is unknown; generation {} may already be published. Check the current snapshot before retrying: {error}{cause}", input.generation)
            } else {
                error.to_string()
            };
            PyValueError::new_err(message)
        })?;
    status(
        py,
        &format!(
            "Location snapshot published in {:.1} s.",
            sending.elapsed().as_secs_f64()
        ),
    )?;
    steps(py, &[(DevPhase::Publish, DevStepState::Finished)], None)?;
    Ok(Ok((
        PublishedGeneration {
            record,
            refresh_at,
            state_locations: locations,
            missing_secrets,
            secrets_needed_by,
        },
        (project.discovered, compiled),
        database_files,
    )))
}

/// One-shot publication and the supervisor's private stdio runtime share the same compiler path.
#[pyfunction]
#[pyo3(signature = (**options))]
pub(crate) fn run_location_command<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<i32> {
    run_location(py, options, None)
}

/// CLI dispatch retains the verified worker through invocation history delivery.
pub(crate) fn run_location<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
    recall: Option<&InvocationRecall>,
) -> PyResult<i32> {
    let arguments = location_arguments(py, options.clone())?;
    if arguments
        .value("action")?
        .extract::<Option<String>>()?
        .as_deref()
        == Some("execute")
    {
        let directory = arguments
            .value("project_dir")?
            .extract::<std::path::PathBuf>()?;
        let input = metadata(py, &arguments, &directory)?;
        let bearer = std::env::var("SQLBUILD_RUN_TOKEN")
            .map_err(|_| PyValueError::new_err("execute requires SQLBUILD_RUN_TOKEN"))?;
        let identity = (
            arguments.value("run_id")?.extract::<String>()?,
            arguments.value("claim_id")?.extract::<String>()?,
        );
        let server_url: String = arguments.value("server_url")?.extract()?;
        set_discovery_source(DiscoverySource::Saved(saved_discovered_sets(
            py,
            (&server_url, &bearer),
            (&identity.0, &identity.1),
        )?));
        let ((snapshot, blocked, compiled), project) = compile_location(py, &arguments, &input)?;
        return execute_worker(
            py,
            ((&snapshot, &compiled), project, blocked),
            (&arguments, &input),
            (&bearer, identity, recall),
        );
    }
    if arguments
        .value("action")?
        .extract::<Option<String>>()?
        .as_deref()
        == Some("runtime")
    {
        return run_runtime(py, options.unwrap_or_else(|| PyDict::new(py)));
    }
    let publication = (|| {
        let kept_files = match arguments.value("image_id")?.extract::<Option<String>>()? {
            Some(_) => None,
            None => {
                let directory = arguments
                    .value("project_dir")?
                    .extract::<std::path::PathBuf>()?;
                let stamps = py.detach(|| published_file_stamps(&directory));
                Some((directory, stamps))
            }
        };
        discover_for_publication(
            &arguments,
            DiscoveryPublishRequest {
                generation: arguments
                    .value("generation")?
                    .extract::<Option<i64>>()?
                    .unwrap_or(1),
                rediscover: None,
                previous: Default::default(),
                seed: true,
            },
        )?;
        let (PublishedGeneration { record, .. }, _, database_files) =
            with_set_retries(|| publish_location(py, (&arguments, false)))?.map_err(|failure| {
                PyValueError::new_err(format!(
                    "Compile failed: {} rule findings",
                    failure.finding_count
                ))
            })?;
        if let Some((directory, stamps)) = kept_files {
            let local_files = location_database_files(&directory, database_files);
            let stamps = without_location_databases(stamps, &directory, &local_files);
            let ids = (record.location_id, record.snapshot_id);
            if let Err(error) = py.detach(|| write_snapshot_files(&directory, ids, &stamps)) {
                write_stderr(
                    py,
                    &format!(
                        "Snapshot {} was published, but its file copy could not be kept, so a job group member that starts on it after a newer version fails: {error}\n",
                        record.snapshot_id
                    ),
                )?;
            }
        }
        let output = serde_json::to_string(&record)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        write_console(py, "stdout", &format!("{output}\n")).map_err(|error| {
            PyValueError::new_err(format!(
                "Snapshot {} was published, but result delivery failed: {error}",
                record.snapshot_id
            ))
        })?;
        Ok(0)
    })();
    if publication.is_err() {
        status(py, "Location command failed.")?;
    }
    publication
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_orchestration_snapshot, module)?,
            wrap_pyfunction!(run_location_command, module)?,
        ],
    )?;
    Ok(())
}

pub(super) fn state_locations<'py>(
    snapshot: &NativeOrchestrationSnapshot,
    project: &ProjectAdapter<'py>,
    compiled: &Bound<'py, PyAny>,
) -> PyResult<Vec<WarehouseStateLocation>> {
    let mut locations =
        sqlbuild_orchestration::snapshots::main::reads::state_destinations::state_destinations(
            &snapshot.input.nodes,
        );
    let target_database: Option<String> =
        field(&field(compiled, "project")?, "effective_target_database")?.extract()?;
    for own in own_tables_locations(project, compiled)? {
        if !locations
            .iter()
            .any(|node| same_schema(node, &own, target_database.as_deref()))
        {
            locations.insert(own);
        }
    }
    Ok(locations.into_iter().collect())
}
