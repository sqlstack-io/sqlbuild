//! Compile TOML jobs and groups and Python calendars and sensors against retained graph data before publication.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::path::Path;

use dagnet_control::scheduler::models::Schedule;
use dagnet_project::orchestration_files::models::{
    FilePosition, InitialStatus, JobGroupDependencies, RunFile, ScheduleSource,
};
use dagnet_project::rules::main::check_job_concurrency_limits::check_job_concurrency_limits;
use dagnet_project::rules::main::resolve_job_concurrency_limits::resolve_job_concurrency_limits;
use dagnet_project::rules::models::JobConcurrencyLimits;
use dagnet_server::declarations::models::{
    DeclaredAt, JobConcurrencySlots, ResolvedConcurrency, TriggerDefinition,
};
use dagnet_server::groups::models::{GroupWaits, StartBy};
use dagnet_server::scheduler::models::TriggerStatus;
use pyo3::IntoPyObject;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use serde_json::Value;
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_cli::argv::main::job_settings_arguments::job_settings_arguments;
use sqlbuild_config::project::main::load_job_concurrency_limits::load_job_concurrency_limits;
use sqlbuild_config::project::main::project_config_paths::project_config_paths;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_discovery::orchestration_files::models::{
    JobWorkFile, NamedModule, OrchestrationInventory,
};
use sqlbuild_orchestration::declarations::main::definitions::snapshot_definitions::snapshot_definitions;
use sqlbuild_orchestration::declarations::main::groups::group_dependencies::group_dependencies;
use sqlbuild_orchestration::declarations::main::groups::group_wait_reasons::group_wait_reasons;
use sqlbuild_orchestration::declarations::models::{
    Definitions, JanitorOptions, JobWork, TriggerDeclaration,
};
use sqlbuild_orchestration::declarations::types::JobDefinition;
use sqlbuild_orchestration::declarations::types::JobGroupDefinition;
use sqlbuild_orchestration::snapshots::constants::DECLARATIONS_DOCUMENT;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use sqlbuild_python_front::command_runtime::main::configured_build_functions::configured_build_functions;

use crate::graph::models::ProjectSelection;
use crate::job_settings::constants::{BUILD_FUNCTIONS_SETTING, FUNCTION_NODE_KINDS};
use crate::native_host::main::compile_calendars::compile_calendars;
use crate::native_host::main::compile_sensors::compile_sensors;
use crate::native_host::main::orchestration_provider_usages::orchestration_provider_usages;
use crate::native_host::models::CalendarRequest;
use crate::project_snapshot::_helpers::snapshot::snapshot_declaration_sources::declaration_sources;
use crate::project_snapshot::_helpers::snapshot::snapshot_providers::with_orchestration_consumers;
use crate::project_snapshot::types::PublishedSettings;
use sqlbuild_python_base::orchestration_reads::main::dependency_failures::dependency_failures;
use sqlbuild_python_base::orchestration_reads::main::imported_declarations::imported_declarations;
use sqlbuild_python_base::orchestration_reads::main::run_controls::run_controls;
use sqlbuild_python_base::orchestration_reads::main::run_resources::run_resources;
use sqlbuild_python_base::orchestration_reads::models::ImportedDeclarations;
use sqlbuild_python_front::discovery::main::sources::member_deadlines::member_deadlines;
use sqlbuild_python_front::discovery::main::sources::member_floors::member_floors;
use sqlbuild_rules::dsl_headers::main::description_line_count::description_line_count;
use sqlbuild_rules::lint_text::main::resolve_format_settings::resolve_format_settings;
use sqlbuild_rules::lint_text::models::FormatSettings;

/// What a job file's runs do, as the published definition carries it.
fn job_work(work: &JobWorkFile) -> JobWork {
    match work {
        JobWorkFile::Build => JobWork::Build,
        JobWorkFile::Clone {
            from,
            hard_copy,
            concurrency,
        } => JobWork::Clone {
            from: from.value.clone(),
            hard_copy: *hard_copy,
            concurrency: *concurrency,
        },
        JobWorkFile::Janitor(janitor) => JobWork::Janitor(JanitorOptions {
            retention_days: janitor.retention_days,
            direct_state_history_versions: janitor.direct_state_history_versions,
            keep_in_use: janitor.keep_in_use,
        }),
    }
}

/// Where a TOML job or group is declared: its file and the line of its `name`.
fn file_site(path: &str, position: FilePosition) -> Option<DeclaredAt> {
    Some(DeclaredAt {
        path: path.to_owned(),
        line: u32::try_from(position.line).unwrap_or(u32::MAX),
    })
}

/// Whether a declaration with `targets` applies to `target`.
pub(crate) fn declared_for(targets: &[String], target: &str) -> bool {
    targets.is_empty() || targets.iter().any(|name| name == target)
}

/// A run's cron trigger, or the calendar it asks for; neither when it has no schedule.
fn run_schedule(
    (path, run): (&str, &RunFile),
) -> PyResult<(Option<TriggerDefinition>, Option<CalendarRequest>)> {
    let Some(schedule) = &run.schedule else {
        return Ok((None, None));
    };
    let name: &str = &run.name.value;
    let starts_at = schedule
        .starts_at
        .as_ref()
        .map(|starts_at| serde_json::from_value(Value::String(starts_at.value.clone())))
        .transpose()
        .map_err(|error| PyValueError::new_err(format!("{path}: schedule starts_at: {error}")))?;
    let trigger = TriggerDefinition {
        description: run.description.clone(),
        job_key: name.to_owned(),
        schedule: Schedule::Cron {
            expression: String::new(),
            timezone: schedule.timezone.value.clone(),
        },
        starts_at,
        default_status: match schedule.default_status {
            InitialStatus::Running => TriggerStatus::Running,
            InitialStatus::Paused => TriggerStatus::Paused,
        },
        targets: run.targets.iter().cloned().collect(),
        declared_at: file_site(path, run.name.position),
    };
    Ok(match &schedule.source {
        ScheduleSource::Cron(expression) => (
            Some(TriggerDefinition {
                schedule: Schedule::Cron {
                    expression: expression.value.clone(),
                    timezone: schedule.timezone.value.clone(),
                },
                ..trigger
            }),
            None,
        ),
        ScheduleSource::Calendar(calendar) => (
            None,
            Some(CalendarRequest {
                calendar: calendar.value.clone(),
                timezone: schedule.timezone.value.clone(),
                trigger,
            }),
        ),
    })
}

/// Refuse a calendar or sensor that compile declared but import did not define, or the reverse.
fn matching_imports(
    (kind, declared): (&str, &[NamedModule]),
    imported: BTreeSet<&str>,
) -> PyResult<()> {
    if let Some(module) = declared
        .iter()
        .find(|module| !imported.contains(module.name.as_str()))
    {
        let FilePosition { line, column } = module.position;
        return Err(PyValueError::new_err(format!(
            "{}:{line}:{column}: {kind} '{}' is declared here, but importing the module does not \
             define it; assign it to a module-level name or list",
            module.path, module.name
        )));
    }
    let names: BTreeSet<&str> = declared.iter().map(|module| module.name.as_str()).collect();
    if let Some(name) = imported.difference(&names).next() {
        return Err(PyValueError::new_err(format!(
            "{kind} '{name}' is defined when its module is imported, but no module under \
             orchestration/ declares it with a literal name; call {kind}(...) in the module itself"
        )));
    }
    Ok(())
}

/// Each job concurrency limit the run takes, with its amount and the job concurrency limit on `target`, once the shared job concurrency limit rule accepts it.
fn run_job_concurrency_limits(
    (kind, run): (&str, &RunFile),
    limits: &JobConcurrencyLimits,
    target: &str,
) -> PyResult<BTreeMap<String, JobConcurrencySlots>> {
    check_job_concurrency_limits(
        (kind, &run.name.value),
        &run.targets,
        &run.job_concurrency_limits,
        (limits, PROJECT_CONFIG_FILENAME),
    )
    .map_err(|problem| PyValueError::new_err(problem.message))?;
    resolve_job_concurrency_limits(&run.job_concurrency_limits, limits, target)
        .map(|(job_concurrency_limit, amount, limit)| {
            let slots = NonZeroU32::new(amount).zip(NonZeroU32::new(limit));
            let Some((amount, limit)) = slots else {
                return Err(PyValueError::new_err(format!(
                    "{} takes job concurrency limit {job_concurrency_limit}, which the project does not declare with room for its slots",
                    run.name.value
                )));
            };
            Ok((job_concurrency_limit.to_owned(), JobConcurrencySlots { amount, limit }))
        })
        .collect()
}

/// The job's own `build_functions` setting when it has one, otherwise the configured value.
pub(crate) fn job_builds_functions(settings: &BTreeMap<String, Value>, configured: bool) -> bool {
    settings
        .get(BUILD_FUNCTIONS_SETTING)
        .and_then(Value::as_bool)
        .unwrap_or(configured)
}

/// `selection` without its functions when the job does not build them, so it neither writes nor claims them, and waits on the group member that does.
pub(crate) fn without_unbuilt_functions(
    selection: BTreeSet<String>,
    builds: bool,
) -> BTreeSet<String> {
    if builds {
        return selection;
    }
    selection
        .into_iter()
        .filter(|key| {
            key.split_once(':')
                .is_none_or(|(kind, _)| !FUNCTION_NODE_KINDS.contains(&kind))
        })
        .collect()
}

/// The job's own `concurrency` setting when it has one, otherwise the target's resolved value.
fn job_concurrency(
    settings: &BTreeMap<String, Value>,
    target: ResolvedConcurrency,
) -> ResolvedConcurrency {
    match settings.get("concurrency").and_then(Value::as_u64) {
        Some(limit) => ResolvedConcurrency { limit },
        None => target,
    }
}

pub(crate) fn compile_declarations(
    py: Python<'_>,
    mut input: SnapshotInput,
    ((project_dir, graph, selected), (concurrency, (discovered_inputs, effective_target))): (
        (&Path, &ProjectGraph, &ProjectSelection),
        PublishedSettings<'_, '_>,
    ),
    (inventory, declarations): (&OrchestrationInventory, Vec<Bound<'_, PyAny>>),
) -> PyResult<SnapshotInput> {
    if inventory.is_empty() && declarations.is_empty() {
        return Ok(input);
    }
    if ["jobs", "groups", "triggers", "calendar_renewals"]
        .iter()
        .any(|key| input.documents.contains_key(*key))
    {
        return Err(PyValueError::new_err(
            "authored declarations cannot overwrite snapshot job or trigger documents",
        ));
    }
    let ImportedDeclarations {
        calendars: authored_calendars,
        calendar_descriptions,
        sensors: authored_sensors,
    } = imported_declarations(py, declarations)?;
    matching_imports(
        ("calendar", &inventory.calendars),
        authored_calendars.keys().map(String::as_str).collect(),
    )?;
    matching_imports(
        ("sensor", &inventory.sensors),
        authored_sensors
            .iter()
            .filter_map(|sensor| sensor.name.as_deref())
            .collect(),
    )?;
    if let Some(document) = input.documents.get_mut("providers") {
        let used_by = orchestration_provider_usages(
            py,
            project_dir,
            (&authored_sensors, &authored_calendars, &input.target),
        )?;
        with_orchestration_consumers(document, used_by);
    }
    let format: FormatSettings =
        resolve_format_settings(project_dir).map_err(PyValueError::new_err)?;
    let mut described: Vec<(&str, String, String)> = Vec::new();
    described.extend(inventory.jobs.iter().map(|(_, job)| {
        let run = &job.run;
        ("job", run.name.value.clone(), run.description.clone())
    }));
    described.extend(inventory.groups.iter().map(|(_, group)| {
        let run = &group.run;
        ("job group", run.name.value.clone(), run.description.clone())
    }));
    described.extend(
        authored_sensors.iter().filter_map(|sensor| {
            Some(("sensor", sensor.name.clone()?, sensor.description.clone()))
        }),
    );
    described.extend(
        calendar_descriptions
            .into_iter()
            .map(|(name, description)| ("calendar", name, description)),
    );
    for (kind, name, description) in described {
        let limit: i64 = format.max_description_lines;
        let lines: usize = description_line_count(&description, format.line_width);
        if i64::try_from(lines).unwrap_or(i64::MAX) > limit {
            return Err(PyValueError::new_err(format!(
                "{kind} '{name}' description exceeds {limit} lines; shorten it to {limit} lines \
                 and move detail into documentation"
            )));
        }
    }
    let tokens = |value: &str| {
        value
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let job_concurrency_limits: JobConcurrencyLimits =
        load_job_concurrency_limits(&project_config_paths(project_dir)).map_err(|_| {
            PyValueError::new_err("cannot read [job_concurrency_limits] of sqlbuild_project.toml")
        })?;
    let builds_functions: bool =
        configured_build_functions(discovered_inputs, &effective_target.into_pyobject(py)?)?
            .extract::<Option<(String, bool)>>()?
            .is_none_or(|(_, builds)| builds);
    let mut jobs: BTreeMap<String, JobDefinition> = BTreeMap::new();
    let mut triggers: BTreeMap<String, TriggerDefinition> = BTreeMap::new();
    let mut calendar_requests: Vec<CalendarRequest> = Vec::new();
    for (path, job) in &inventory.jobs {
        let run = &job.run;
        if !declared_for(&run.targets, &input.target) {
            continue;
        }
        let name: &str = &run.name.value;
        job_settings_arguments(&job.settings)
            .map_err(|error| PyValueError::new_err(format!("job {name} settings: {error}")))?;
        let exclude: Option<String> = job
            .exclude
            .as_ref()
            .map(|exclude| exclude.value.clone())
            .filter(|exclude| !exclude.trim().is_empty());
        let selection: BTreeSet<String> = match &job.select {
            Some(select) => selected
                .run_keys(
                    graph,
                    &tokens(&select.value),
                    &tokens(exclude.as_deref().unwrap_or_default()),
                )
                .map_err(|error| PyValueError::new_err(format!("job {name}: {error}")))?,
            None => BTreeSet::new(),
        };
        let selection: BTreeSet<String> = without_unbuilt_functions(
            selection,
            job_builds_functions(&job.settings, builds_functions),
        );
        let resources = job
            .resources
            .as_ref()
            .map(|resources| run_resources(name, &resources.value))
            .transpose()?;
        let (trigger, calendar) = run_schedule((path, run))?;
        triggers.extend(trigger.map(|trigger| (name.to_owned(), trigger)));
        calendar_requests.extend(calendar);
        let controls = run_controls(run);
        jobs.insert(
            name.to_owned(),
            JobDefinition {
                description: run.description.clone(),
                selection,
                settings: job.settings.clone(),
                job_concurrency_limits: run_job_concurrency_limits(
                    ("job", run),
                    &job_concurrency_limits,
                    &input.target,
                )?,
                resolved_concurrency: Some(job_concurrency(&job.settings, concurrency)),
                select: job.select.as_ref().map(|select| select.value.clone()),
                exclude,
                targets: run.targets.iter().cloned().collect(),
                declared_at: file_site(path, run.name.position),
                owner: controls.owner,
                overlap: controls.overlap,
                on_failure: controls.on_failure,
                resources,
                work: job_work(&job.work),
            },
        );
    }
    let mut groups: BTreeMap<String, JobGroupDefinition> = BTreeMap::new();
    for (path, group) in &inventory.groups {
        let run = &group.run;
        if !declared_for(&run.targets, &input.target) {
            continue;
        }
        let name: &str = &run.name.value;
        let members: BTreeSet<String> = group.jobs.iter().map(|job| job.value.clone()).collect();
        if members.len() != group.jobs.len() {
            return Err(PyValueError::new_err(format!(
                "job group {name} lists a job twice"
            )));
        }
        let members: BTreeSet<String> = members
            .into_iter()
            .filter(|member| jobs.contains_key(member))
            .collect();
        if members.is_empty() {
            continue;
        }
        let GroupWaits {
            lineage,
            waits: dependencies,
            not_waited_for,
        } = group_dependencies(
            (name, &input),
            &jobs,
            (&members, &member_exclusions(&group.dependencies, &members)),
        )
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let schedule_zone: Option<&str> = run
            .schedule
            .as_ref()
            .map(|schedule| schedule.timezone.value.as_str());
        let selection: BTreeSet<String> = members
            .iter()
            .flat_map(|member| jobs[member].selection.iter().cloned())
            .collect();
        let (trigger, calendar) = run_schedule((path, run))?;
        triggers.extend(trigger.map(|trigger| (name.to_owned(), trigger)));
        calendar_requests.extend(calendar);
        let controls = run_controls(run);
        groups.insert(
            name.to_owned(),
            JobGroupDefinition {
                job: JobDefinition {
                    description: run.description.clone(),
                    selection,
                    settings: BTreeMap::new(),
                    job_concurrency_limits: run_job_concurrency_limits(
                        ("job group", run),
                        &job_concurrency_limits,
                        &input.target,
                    )?,
                    resolved_concurrency: Some(concurrency),
                    select: None,
                    exclude: None,
                    targets: run.targets.iter().cloned().collect(),
                    declared_at: file_site(path, run.name.position),
                    owner: controls.owner,
                    overlap: controls.overlap,
                    on_failure: controls.on_failure,
                    resources: None,
                    work: JobWork::Build,
                },
                wait_reasons: group_wait_reasons(&input, &jobs, &lineage),
                jobs: dependencies,
                dependency_failure: dependency_failures(&group.dependencies, &members),
                start_by: member_times(
                    member_deadlines(&group.dependencies, schedule_zone),
                    (name, &members),
                )?,
                not_before: member_times(
                    member_floors(&group.dependencies, schedule_zone),
                    (name, &members),
                )?,
                not_waited_for,
                pin_version: group.pin_version,
            },
        );
    }
    let Definitions {
        jobs,
        groups,
        triggers,
        calendar_renewals,
        sensors,
        ..
    } = compile_sensors(
        py,
        (project_dir, &input, (graph, selected)),
        authored_sensors,
        compile_calendars(
            py,
            project_dir,
            (&authored_calendars, calendar_requests),
            Definitions {
                jobs,
                groups,
                triggers,
                ..Definitions::default()
            },
        )?,
    )?;
    let triggers: BTreeMap<_, _> = triggers
        .into_iter()
        .map(|(name, trigger)| (name, TriggerDeclaration::Schedule(trigger)))
        .chain(
            sensors
                .into_iter()
                .map(|(name, sensor)| (name, TriggerDeclaration::Sensor(sensor))),
        )
        .collect();
    for (key, document) in [
        (
            DECLARATIONS_DOCUMENT,
            serde_json::to_value(declaration_sources(
                (
                    project_dir,
                    (py.version_info().major, py.version_info().minor),
                ),
                inventory,
                (
                    jobs.keys()
                        .chain(groups.keys())
                        .map(String::as_str)
                        .collect(),
                    &triggers,
                ),
            )?),
        ),
        ("jobs", serde_json::to_value(jobs)),
        ("groups", serde_json::to_value(groups)),
        ("triggers", serde_json::to_value(triggers)),
    ]
    .into_iter()
    .chain(
        (!calendar_renewals.is_empty())
            .then(|| ("calendar_renewals", serde_json::to_value(calendar_renewals))),
    ) {
        input.documents.insert(
            key.into(),
            document.map_err(|error| PyValueError::new_err(error.to_string()))?,
        );
    }
    snapshot_definitions(&input).map_err(|error| PyValueError::new_err(error.to_string()))?;
    Ok(input)
}

/// Each of `members`' own members `wait_for = { exclude }` names; members declared only for other targets drop out.
pub(crate) fn member_exclusions(
    dependencies: &JobGroupDependencies,
    members: &BTreeSet<String>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut exclusions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (member, settings) in &dependencies.members {
        if !members.contains(member) {
            continue;
        }
        let names: BTreeSet<String> = settings
            .exclude
            .iter()
            .filter(|name| members.contains(&name.value))
            .map(|name| name.value.clone())
            .collect();
        exclusions.insert(member.clone(), names);
    }
    exclusions
}

/// The group `name`'s members' times of day read by compile, for its `members` only.
fn member_times(
    read: Result<BTreeMap<String, StartBy>, (FilePosition, String)>,
    (name, members): (&str, &BTreeSet<String>),
) -> PyResult<BTreeMap<String, StartBy>> {
    let mut times =
        read.map_err(|(_, message)| PyValueError::new_err(format!("job group {name}: {message}")))?;
    times.retain(|member, _| members.contains(member));
    Ok(times)
}
