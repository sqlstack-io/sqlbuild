//! The command target's jobs, loaded when a selector names one or `--changed` needs triggered jobs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::thread::LocalKey;

use pyo3::IntoPyObject;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{PyResult, Python};
use serde_json::Value;
use sqlbuild_analysis::graph::main::parse_selector::parse_selector;
use sqlbuild_analysis::graph::models::{JobSelection, ParsedSelector};
use sqlbuild_analysis::job_settings::main::declared_runs::declared_runs;
use sqlbuild_analysis::job_settings::models::DeclaredRun;
use sqlbuild_cli::native_commands::main::effective_target::effective_target;
use sqlbuild_discovery::orchestration_files::models::{OrchestrationInventory, RunFile};

use crate::compiled_project::constants::JOB_SELECTOR_KINDS;
use crate::compiled_project::constants::SELECTOR_INTERSECTION;
use crate::compiled_project::constants::SENSOR_RUN_ARGUMENT;
use crate::job_settings::constants::JANITOR_JOB_SELECTION;
use crate::job_settings::types::PinnedJobs;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;

/// Each job and group's selection, and the names of those a schedule or sensor starts.
type Catalog = (BTreeMap<String, JobSelection>, BTreeSet<String>);

/// A frozen job run's job, the selectors of its frozen nodes and its settings.
type FrozenJob = (String, Vec<String>, BTreeMap<String, Value>);

/// The running command's project directory, its `--target`, the jobs a frozen ad-hoc build pins or the job a frozen job run builds and, once loaded, its jobs and their settings.
struct JobScope {
    project_dir: PathBuf,
    selected_target: Option<String>,
    pinned: Option<PinnedJobs>,
    frozen: Option<FrozenJob>,
    catalog: Option<(Catalog, BTreeMap<String, DeclaredRun>)>,
}

thread_local! {
    /// Per thread, since a command resolves its selectors on the thread that dispatches it.
    static JOB_SCOPE: RefCell<Option<JobScope>> = const { RefCell::new(None) };
    /// The settings the running command's own command line gives, which replace named jobs'.
    static GIVEN_SETTINGS: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Run `run` with `slot` holding `value`, restoring what it held before.
fn swapped<S: 'static, T>(
    slot: &'static LocalKey<RefCell<S>>,
    value: S,
    run: impl FnOnce() -> T,
) -> T {
    let previous: S = slot.with(|current| current.replace(value));
    let result: T = run();
    slot.with(|current| *current.borrow_mut() = previous);
    result
}

/// Run one command whose command line gives `given` settings, restoring the enclosing ones after.
pub(crate) fn with_given_settings<T>(given: BTreeSet<String>, run: impl FnOnce() -> T) -> T {
    swapped(&GIVEN_SETTINGS, given, run)
}

/// The settings the running command's command line gives.
pub(crate) fn given_settings() -> BTreeSet<String> {
    GIVEN_SETTINGS.with(|current| current.borrow().clone())
}

/// The scope of a command run from `project_dir` for `selected_target`, its jobs not yet loaded.
fn job_scope((project_dir, selected_target): (PathBuf, Option<String>)) -> JobScope {
    JobScope {
        project_dir,
        selected_target,
        pinned: None,
        frozen: None,
        catalog: None,
    }
}

/// Run one command with jobs selectable from `project_dir`, restoring the enclosing scope after.
pub(crate) fn with_job_scope<T>(
    directory: (PathBuf, Option<String>),
    run: impl FnOnce() -> T,
) -> T {
    within_job_scope(job_scope(directory), run)
}

/// Run one command with only `job` declared, as its frozen run pins it: its nodes and settings.
pub(crate) fn with_frozen_job<T>(
    directory: (PathBuf, Option<String>),
    (job, select, settings): (&str, Vec<String>, BTreeMap<String, Value>),
    run: impl FnOnce() -> T,
) -> T {
    let frozen: FrozenJob = (job.to_owned(), select, settings);
    within_job_scope(
        JobScope {
            frozen: Some(frozen),
            ..job_scope(directory)
        },
        run,
    )
}

/// Run one command with only the `pinned` jobs declared, each selecting exactly its frozen nodes; the project's other jobs stay selectable and still trigger.
pub(crate) fn with_frozen_jobs<T>(
    directory: (PathBuf, Option<String>),
    pinned: PinnedJobs,
    run: impl FnOnce() -> T,
) -> T {
    within_job_scope(
        JobScope {
            pinned: Some(pinned),
            ..job_scope(directory)
        },
        run,
    )
}

/// Only the frozen `job`, selecting its frozen nodes, with its selectors as written in the project's `catalog`, which decide the functions that take its settings.
fn frozen_catalog(
    (catalog, _): Catalog,
    (job, select, settings): FrozenJob,
) -> (Catalog, BTreeMap<String, DeclaredRun>) {
    let written: Option<(Vec<String>, Vec<String>)> = match catalog.get(&job) {
        Some(JobSelection::Job {
            select, exclude, ..
        }) => Some((select.clone(), exclude.clone())),
        _ => None,
    };
    let selection = JobSelection::Job {
        select,
        exclude: Vec::new(),
        written,
    };
    let declared = DeclaredRun::Job {
        settings,
        retry: None,
    };
    (
        (BTreeMap::from([(job.clone(), selection)]), BTreeSet::new()),
        BTreeMap::from([(job, declared)]),
    )
}

/// The project's catalog with each pinned job selecting its frozen nodes as a job run selects them, a loader with its source, and only the pinned jobs declared.
fn pinned_catalog(
    (mut catalog, triggered): Catalog,
    pinned: &PinnedJobs,
) -> (Catalog, BTreeMap<String, DeclaredRun>) {
    let mut declared: BTreeMap<String, DeclaredRun> = BTreeMap::new();
    for (name, (select, settings)) in pinned {
        let selection = match select.is_empty() {
            true => JobSelection::Resolved {
                keys: Vec::new(),
                written: None,
            },
            false => JobSelection::Job {
                select: select.clone(),
                exclude: Vec::new(),
                written: None,
            },
        };
        catalog.insert(name.clone(), selection);
        declared.insert(
            name.clone(),
            DeclaredRun::Job {
                settings: settings.clone(),
                retry: None,
            },
        );
    }
    ((catalog, triggered), declared)
}

fn within_job_scope<T>(scope: JobScope, run: impl FnOnce() -> T) -> T {
    swapped(&JOB_SCOPE, Some(scope), run)
}

/// The jobs `selectors` name, as `job:<name>` or as a bare job name.
pub(crate) fn selected_jobs(
    selectors: &[String],
    catalog: &BTreeMap<String, JobSelection>,
) -> BTreeSet<String> {
    ordered_jobs(selectors, catalog).into_iter().collect()
}

/// The jobs `selectors` name, each once in the order first named.
pub(crate) fn ordered_jobs(
    selectors: &[String],
    catalog: &BTreeMap<String, JobSelection>,
) -> Vec<String> {
    let mut jobs: Vec<String> = Vec::new();
    let parts = selectors
        .iter()
        .flat_map(|selector| selector.split(char::is_whitespace))
        .flat_map(|token| token.split(SELECTOR_INTERSECTION));
    for part in parts {
        let Ok(ParsedSelector::Kind { kind, value, .. }) = parse_selector(part) else {
            continue;
        };
        if JOB_SELECTOR_KINDS.contains(&kind.as_str())
            && catalog.contains_key(&value)
            && !jobs.contains(&value)
        {
            jobs.push(value);
        }
    }
    jobs
}

pub(crate) fn job_catalog(py: Python<'_>) -> PyResult<Option<Catalog>> {
    Ok(loaded_jobs(py)?.map(|(catalog, _)| catalog))
}

/// The project directory of the running command's job scope, if it has one.
pub(crate) fn job_scope_project_dir() -> Option<PathBuf> {
    JOB_SCOPE.with(|scope| {
        scope
            .borrow()
            .as_ref()
            .map(|scope| scope.project_dir.clone())
    })
}

/// The target the running command's job scope builds for: the selected one, else the project's default; none outside a command.
pub(crate) fn job_scope_target() -> PyResult<Option<String>> {
    let Some((project_dir, selected_target)) = JOB_SCOPE.with(|scope| {
        scope
            .borrow()
            .as_ref()
            .map(|scope| (scope.project_dir.clone(), scope.selected_target.clone()))
    }) else {
        return Ok(None);
    };
    effective_target(&project_dir, selected_target).map_err(PyValueError::new_err)
}

/// Each job's `[settings]` and `[retry]` and each group's jobs declared for the command's target; none outside a command.
pub(crate) fn job_declarations(py: Python<'_>) -> PyResult<Option<BTreeMap<String, DeclaredRun>>> {
    Ok(loaded_jobs(py)?.map(|(_, declared)| declared))
}

fn loaded_jobs(py: Python<'_>) -> PyResult<Option<(Catalog, BTreeMap<String, DeclaredRun>)>> {
    let Some(loaded) =
        JOB_SCOPE.with(|scope| scope.borrow().as_ref().map(|scope| scope.catalog.clone()))
    else {
        return Ok(None);
    };
    if loaded.is_some() {
        return Ok(loaded);
    }
    let Some((project_dir, selected_target, pinned, frozen)) = JOB_SCOPE.with(|scope| {
        scope.borrow().as_ref().map(|scope| {
            (
                scope.project_dir.clone(),
                scope.selected_target.clone(),
                scope.pinned.clone(),
                scope.frozen.clone(),
            )
        })
    }) else {
        return Ok(None);
    };
    let target: Option<String> =
        effective_target(&project_dir, selected_target).map_err(PyValueError::new_err)?;
    let inventory: OrchestrationInventory =
        orchestration_declarations(project_dir.clone().into_pyobject(py)?.as_any())?;
    let catalog: Catalog = inventory_catalog(&inventory, target.as_deref());
    let loaded = match (&pinned, frozen) {
        (Some(pinned), _) => pinned_catalog(catalog, pinned),
        (None, Some(frozen)) => frozen_catalog(catalog, frozen),
        (None, None) => (catalog, declared_runs(&inventory, target.as_deref())),
    };
    JOB_SCOPE.with(|scope| {
        if let Some(scope) = scope.borrow_mut().as_mut() {
            scope.catalog = Some(loaded.clone());
        }
    });
    Ok(Some(loaded))
}

/// Each job's selector tokens and each group's members declared for `target`, and the names a schedule or sensor starts there.
fn inventory_catalog(inventory: &OrchestrationInventory, target: Option<&str>) -> Catalog {
    catalog_where(inventory, |targets: &[String]| {
        targets.is_empty() || target.is_some_and(|target| targets.iter().any(|name| name == target))
    })
}

/// Each job's selector tokens and each group's members `declared_for` accepts the targets of.
pub(crate) fn catalog_where(
    inventory: &OrchestrationInventory,
    declared_for: impl Fn(&[String]) -> bool,
) -> Catalog {
    let tokens = |value: &str| value.split_whitespace().map(str::to_owned).collect();
    let mut catalog: BTreeMap<String, JobSelection> = BTreeMap::new();
    let mut triggered: BTreeSet<String> = BTreeSet::new();
    let mut add = |run: &RunFile, selection: JobSelection| {
        if declared_for(&run.targets) {
            if run.schedule.is_some() {
                triggered.insert(run.name.value.clone());
            }
            catalog.insert(run.name.value.clone(), selection);
        }
    };
    for (_, job) in &inventory.jobs {
        let selection: JobSelection = match &job.select {
            Some(select) => JobSelection::Job {
                select: tokens(&select.value),
                exclude: job
                    .exclude
                    .as_ref()
                    .map(|exclude| tokens(&exclude.value))
                    .unwrap_or_default(),
                written: None,
            },
            None => JobSelection::Unselectable {
                reason: JANITOR_JOB_SELECTION.to_owned(),
            },
        };
        add(&job.run, selection);
    }
    let job_targets: BTreeMap<&str, &[String]> = inventory
        .jobs
        .iter()
        .map(|(_, job)| (job.run.name.value.as_str(), job.run.targets.as_slice()))
        .collect();
    for (_, group) in &inventory.groups {
        add(
            &group.run,
            JobSelection::Group {
                members: group
                    .jobs
                    .iter()
                    .filter(|job| {
                        job_targets
                            .get(job.value.as_str())
                            .is_none_or(|targets| declared_for(targets))
                    })
                    .map(|job| job.value.clone())
                    .collect(),
            },
        );
    }
    for sensor in &inventory.sensors {
        if sensor.targets.as_deref().is_none_or(&declared_for) {
            triggered.extend(
                sensor
                    .job_references
                    .iter()
                    .filter(|(argument, _)| *argument == SENSOR_RUN_ARGUMENT)
                    .map(|(_, job)| job.value.clone()),
            );
        }
    }
    (catalog, triggered)
}
