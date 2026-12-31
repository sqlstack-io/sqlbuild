//! The command target's jobs, loaded when a selector names one or `--changed` needs triggered jobs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use dagnet_project::orchestration_files::models::RunFile;
use dagnet_selector_syntax::selector::constants::JOBPATH_KIND;
use dagnet_selector_syntax::selector::main::parse_selector::parse_selector;
use dagnet_selector_syntax::selector::models::ParsedSelector;
use pyo3::IntoPyObject;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{PyResult, Python};
use sqlbuild_analysis::graph::models::JobSelection;
use sqlbuild_analysis::job_settings::main::declared_runs::declared_runs;
use sqlbuild_analysis::job_settings::main::in_job_folder::in_job_folder;
use sqlbuild_analysis::job_settings::models::DeclaredRun;
use sqlbuild_cli::native_commands::main::effective_target::effective_target;
use sqlbuild_core::thread_scope::main::with_thread_value::with_thread_value;
use sqlbuild_discovery::orchestration_files::models::{JobWorkFile, OrchestrationInventory};

use crate::compiled_project::constants::JOB_SELECTOR_KINDS;
use crate::compiled_project::constants::SELECTOR_INTERSECTION;
use crate::compiled_project::constants::SENSOR_RUN_ARGUMENT;
use crate::job_settings::constants::JANITOR_JOB_SELECTION;
use crate::job_settings::models::FrozenJob;
use crate::job_settings::types::PinnedJobs;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;

/// Each job and group's selection, and the names of those a schedule or sensor starts.
type Catalog = (BTreeMap<String, JobSelection>, BTreeSet<String>);

/// The running command's project directory, its `--target`, whether it builds what it selects, the jobs a frozen ad-hoc build pins and, once loaded, its jobs and their settings, and why its selectors cannot name each job it refuses.
struct JobScope {
    project_dir: PathBuf,
    selected_target: Option<String>,
    builds: bool,
    refused: BTreeMap<String, String>,
    pinned: Option<PinnedJobs>,
    catalog: Option<(Catalog, BTreeMap<String, DeclaredRun>)>,
}

thread_local! {
    /// Per thread, since a command resolves its selectors on the thread that dispatches it.
    static JOB_SCOPE: RefCell<Option<JobScope>> = const { RefCell::new(None) };
    /// The settings the running command's own command line gives, which replace named jobs'.
    static GIVEN_SETTINGS: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Run one command whose command line gives `given` settings, restoring the enclosing ones after.
pub(crate) fn with_given_settings<T>(given: BTreeSet<String>, run: impl FnOnce() -> T) -> T {
    with_thread_value(&GIVEN_SETTINGS, given, run)
}

/// The settings the running command's command line gives.
pub(crate) fn given_settings() -> BTreeSet<String> {
    GIVEN_SETTINGS.with(|current| current.borrow().clone())
}

/// Run one command with jobs selectable from `project_dir`, restoring the enclosing scope after; a command that `builds` refuses clone jobs.
pub(crate) fn with_job_scope<T>(
    (project_dir, selected_target, builds): (PathBuf, Option<String>, bool),
    run: impl FnOnce() -> T,
) -> T {
    within_job_scope(
        JobScope {
            project_dir,
            selected_target,
            builds,
            refused: BTreeMap::new(),
            pinned: None,
            catalog: None,
        },
        run,
    )
}

/// Run one command with only `job` declared, as its frozen run pins it: its nodes, less the functions they call that it did not freeze, its settings, and the selectors its snapshot recorded as written, which decide the functions that take them.
pub(crate) fn with_frozen_job<T>(
    (project_dir, selected_target): (PathBuf, Option<String>),
    FrozenJob {
        job,
        selectors,
        exclude,
        settings,
        written,
    }: FrozenJob,
    run: impl FnOnce() -> T,
) -> T {
    let selection = JobSelection::Job {
        select: selectors,
        exclude,
        written,
        file: None,
    };
    let declared = DeclaredRun::Job {
        settings,
        retry: None,
        file: None,
    };
    let catalog: Catalog = (BTreeMap::from([(job.clone(), selection)]), BTreeSet::new());
    within_job_scope(
        JobScope {
            project_dir,
            selected_target,
            builds: false,
            refused: BTreeMap::new(),
            pinned: None,
            catalog: Some((catalog, BTreeMap::from([(job, declared)]))),
        },
        run,
    )
}

/// Run one command with only the `pinned` jobs declared, each selecting exactly its frozen nodes; the project's other jobs stay selectable and still trigger.
pub(crate) fn with_frozen_jobs<T>(
    (project_dir, selected_target): (PathBuf, Option<String>),
    pinned: PinnedJobs,
    run: impl FnOnce() -> T,
) -> T {
    within_job_scope(
        JobScope {
            project_dir,
            selected_target,
            builds: false,
            refused: BTreeMap::new(),
            pinned: Some(pinned),
            catalog: None,
        },
        run,
    )
}

/// The project's catalog with each pinned job selecting its frozen nodes as a job run selects them, a loader with its source, and only the pinned jobs declared.
fn pinned_catalog(
    (mut catalog, triggered): Catalog,
    pinned: &PinnedJobs,
) -> (Catalog, BTreeMap<String, DeclaredRun>) {
    let mut declared: BTreeMap<String, DeclaredRun> = BTreeMap::new();
    for (name, (select, settings)) in pinned {
        let declared_file: Option<String> = match catalog.get(name) {
            Some(JobSelection::Job { file, .. } | JobSelection::Resolved { file, .. }) => {
                file.clone()
            }
            _ => None,
        };
        let selection = match select.is_empty() {
            true => JobSelection::Resolved {
                keys: Vec::new(),
                written: None,
                file: declared_file.clone(),
                group: false,
            },
            false => JobSelection::Job {
                select: select.clone(),
                exclude: Vec::new(),
                written: None,
                file: declared_file.clone(),
            },
        };
        catalog.insert(name.clone(), selection);
        declared.insert(
            name.clone(),
            DeclaredRun::Job {
                settings: settings.clone(),
                retry: None,
                file: declared_file,
            },
        );
    }
    ((catalog, triggered), declared)
}

fn within_job_scope<T>(scope: JobScope, run: impl FnOnce() -> T) -> T {
    with_thread_value(&JOB_SCOPE, Some(scope), run)
}

/// The jobs `selectors` name, as `job:<name>`, `jobpath:<folder>` or as a bare job name.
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
        if kind == JOBPATH_KIND {
            let in_folder = catalog.iter().filter(|(_, selection)| {
                matches!(
                    selection,
                    JobSelection::Job { file: Some(file), .. }
                        | JobSelection::Resolved { file: Some(file), .. }
                        if in_job_folder(file, &value)
                )
            });
            for (name, _) in in_folder {
                if !jobs.contains(name) {
                    jobs.push(name.clone());
                }
            }
        } else if JOB_SELECTOR_KINDS.contains(&kind.as_str())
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

/// Each job and group as the command's selectors resolve them: a command that builds cannot select a clone job, which [`job_catalog`] still lists for the jobs a schedule starts.
pub(crate) fn selectable_catalog(
    py: Python<'_>,
) -> PyResult<Option<BTreeMap<String, JobSelection>>> {
    let Some((mut catalog, _)) = job_catalog(py)? else {
        return Ok(None);
    };
    JOB_SCOPE.with(|scope| {
        for (name, reason) in scope.borrow().iter().flat_map(|scope| &scope.refused) {
            if let Some(selection) = catalog.get_mut(name) {
                *selection = JobSelection::Unselectable {
                    reason: reason.clone(),
                };
            }
        }
    });
    Ok(Some(catalog))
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

/// Each job's `[settings]` and `[retry]` and each group's jobs declared for the command's target, less the clone jobs a command that builds refuses, so a `jobpath:` folder holding one applies only its other jobs' settings; none outside a command.
pub(crate) fn job_declarations(py: Python<'_>) -> PyResult<Option<BTreeMap<String, DeclaredRun>>> {
    let Some((_, mut declared)) = loaded_jobs(py)? else {
        return Ok(None);
    };
    JOB_SCOPE.with(|scope| {
        for name in scope.borrow().iter().flat_map(|scope| scope.refused.keys()) {
            declared.remove(name);
        }
    });
    Ok(Some(declared))
}

fn loaded_jobs(py: Python<'_>) -> PyResult<Option<(Catalog, BTreeMap<String, DeclaredRun>)>> {
    let Some(scope) = JOB_SCOPE.with(|scope| {
        scope.borrow().as_ref().map(|scope| match &scope.catalog {
            Some(loaded) => Ok(loaded.clone()),
            None => Err((
                scope.project_dir.clone(),
                scope.selected_target.clone(),
                scope.builds,
                scope.pinned.clone(),
            )),
        })
    }) else {
        return Ok(None);
    };
    let (project_dir, selected_target, builds, pinned) = match scope {
        Ok(loaded) => return Ok(Some(loaded)),
        Err(scope) => scope,
    };
    let target: Option<String> =
        effective_target(&project_dir, selected_target).map_err(PyValueError::new_err)?;
    let inventory: OrchestrationInventory =
        orchestration_declarations(project_dir.clone().into_pyobject(py)?.as_any())?;
    let catalog: Catalog = inventory_catalog(&inventory, target.as_deref());
    let refused: BTreeMap<String, String> = match builds {
        true => clone_refusals(&inventory, target.as_deref()),
        false => BTreeMap::new(),
    };
    let loaded = match &pinned {
        Some(pinned) => pinned_catalog(catalog, pinned),
        None => (catalog, declared_runs(&inventory, target.as_deref())),
    };
    JOB_SCOPE.with(|scope| {
        if let Some(scope) = scope.borrow_mut().as_mut() {
            scope.catalog = Some(loaded.clone());
            scope.refused = refused;
        }
    });
    Ok(Some(loaded))
}

/// Each job's selector tokens and each group's members declared for `target`, and the names a schedule or sensor starts there.
fn inventory_catalog(inventory: &OrchestrationInventory, target: Option<&str>) -> Catalog {
    catalog_where(inventory, |targets: &[String]| {
        declared_for(targets, target)
    })
}

/// Whether a job or group declared for `targets` is declared for `target`.
fn declared_for(targets: &[String], target: Option<&str>) -> bool {
    targets.is_empty() || target.is_some_and(|target| targets.iter().any(|name| name == target))
}

/// Why a command that builds cannot select each clone job declared for `target`: it would build the nodes the job copies. Each names the `sqb clone` that runs the job.
fn clone_refusals(
    inventory: &OrchestrationInventory,
    target: Option<&str>,
) -> BTreeMap<String, String> {
    inventory
        .jobs
        .iter()
        .filter(|(_, job)| declared_for(&job.run.targets, target))
        .filter_map(|(_, job)| {
            let JobWorkFile::Clone {
                from,
                hard_copy,
                concurrency,
            } = &job.work
            else {
                return None;
            };
            let name: &str = &job.run.name.value;
            let mut flags: Vec<String> = vec![format!("--from {}", from.value)];
            if let Some(target) = target {
                flags.push(format!("--to {target}"));
            }
            if *hard_copy {
                flags.push("--hard-copy".to_owned());
            }
            if let Some(limit) = concurrency {
                flags.push(format!("--concurrency {limit}"));
            }
            Some((
                name.to_owned(),
                format!(
                    "is a clone job, which copies its nodes from '{}' instead of building them; \
                     run it with `sqb clone {} --select job:{name}`",
                    from.value,
                    flags.join(" ")
                ),
            ))
        })
        .collect()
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
    for (path, job) in &inventory.jobs {
        let selection: JobSelection = match &job.select {
            Some(select) => JobSelection::Job {
                select: tokens(&select.value),
                exclude: job
                    .exclude
                    .as_ref()
                    .map(|exclude| tokens(&exclude.value))
                    .unwrap_or_default(),
                written: None,
                file: Some(path.clone()),
            },
            None => JobSelection::Unselectable {
                reason: format!(
                    "{JANITOR_JOB_SELECTION}; run it with `sqb janitor --job {}`",
                    job.run.name.value
                ),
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
            JobSelection::JobGroup {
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
