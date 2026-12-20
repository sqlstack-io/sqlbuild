//! A location's plan previews, run in its runtime from its last publication over its synced state.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use pyo3::PyErr;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyList, PyString};
use serde_json::{Value, json};
use sqlbuild_orchestration::discovered_sets::types::DiscoveredSets;
use sqlbuild_orchestration::platform::constants::PLAN_PROGRESS_KEY;
use sqlbuild_orchestration::warehouse_metadata::main::location_reads::preview_state_parts::preview_state_parts;
use sqlbuild_orchestration::warehouse_metadata::models::PreviewCopy;
use sqlbuild_state::warehouse_state::main::warehouse_state::warehouse_state;
use sqlbuild_state::warehouse_state::models::WarehouseState;

use crate::bindings::_helpers::cli::argv::parse_cli_invocation;
use crate::bindings::_helpers::cli::dispatch::{Invocation, command_facts, with_routed_request};
use crate::bindings::_helpers::clone::clone_command::clone_plan_document;
use crate::bindings::_helpers::janitor::janitor_command::janitor_plan_document;
use crate::bindings::_helpers::location_command::constants::{
    LOADING_SYNCED_STATE, PLAN_FAILED_CODE,
};
use crate::bindings::_helpers::location_command::snapshot::compiled_upstream;
use crate::bindings::_helpers::location_command::types::{HeldProject, PlannedProject};
use crate::bindings::_helpers::plan_command::plan::PlanProject;
use crate::bindings::_helpers::plan_command::plan::location_plan;
use dagnet_cli::dispatch::models::Dispatch;
use sqlbuild_cli::dispatch::main::command_dispatch::command_dispatch;
use sqlbuild_orchestration::runs::models::RunCommand;
use sqlbuild_python_base::native_host::models::AfterPause;
use sqlbuild_python_base::records::main::fields::attribute_text::attribute_text as attribute;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_compile::compile_driver::main::setup::discovered_target_project::discovered_target_project;
use sqlbuild_python_front::discovered_sets::main::set_discovery_source::set_discovery_source;
use sqlbuild_python_front::discovered_sets::models::DiscoverySource;
use sqlbuild_python_output::recall::main::write_stderr::write_stderr;
use sqlbuild_python_planner::freshness::main::group_freshness_summary::group_freshness_summary;
use sqlbuild_python_planner::planner_phases::main::outputs::with_group_upstream::with_group_upstream;
use sqlbuild_python_planner::planner_phases::main::timing::checked_step::checked_step;
use sqlbuild_python_planner::planner_phases::main::timing::plan_stop_requested::plan_stop_requested;
use sqlbuild_python_planner::planner_phases::models::{PlanStepListener, PlanStopMarker};
use sqlbuild_python_project::group_plan::main::within_group_plan::within_group_plan;
use sqlbuild_python_project::job_settings::main::frozen_selectors::frozen_excludes;
use sqlbuild_python_project::job_settings::main::pinned_plan::pinned_plan;
use sqlbuild_python_project::job_settings::main::within_pinned_build::within_pinned_build;

/// The synced state the runtime plans previews from, and the mirror version it was read at.
struct HeldState {
    version: String,
    state: Arc<WarehouseState>,
}

/// One state for the runtime's life; a newer mirror version replaces it.
static HELD_STATE: Mutex<Option<HeldState>> = Mutex::new(None);

/// The state a request plans from: the held state at its mirror version, else built from its copy file.
fn requested_state(
    held_state: &Mutex<Option<HeldState>>,
    request: &Value,
) -> PyResult<Arc<WarehouseState>> {
    let mut held = held_state.lock().unwrap_or_else(PoisonError::into_inner);
    let version: Option<&str> = request["version"].as_str();
    if let Some(current) = held
        .as_ref()
        .filter(|held| Some(held.version.as_str()) == version)
    {
        return Ok(Arc::clone(&current.state));
    }
    checked_step(LOADING_SYNCED_STATE)?;
    let path: &str = request["copy"].as_str().unwrap_or_default();
    let text: String = std::fs::read_to_string(path)?;
    let copy: PreviewCopy = serde_json::from_str(&text)
        .map_err(|error| PyValueError::new_err(format!("invalid synced copy: {error}")))?;
    let version: String = copy.version.clone();
    let state: Arc<WarehouseState> = Arc::new(warehouse_state(preview_state_parts(
        copy,
        request["consumption"].as_bool().unwrap_or(false),
    )));
    *held = Some(HeldState {
        version,
        state: Arc::clone(&state),
    });
    Ok(state)
}

/// A plan or, when `group`, a group plan's reply, planned from the project [`plan_project`] gives it; a request that project can't serve fails, a group's with no member planned and the failure each member reports.
pub(super) fn plan_reply<'py>(
    py: Python<'py>,
    (held, planned): (Option<&HeldProject<'py>>, &mut PlannedProject<'py>),
    request: &Value,
    group: bool,
) -> PyResult<Value> {
    match plan_project(py, (held, planned), request) {
        Ok(project) if group => runtime_group_plan(py, project, request),
        Ok(project) => {
            AfterPause::ResumeAndCollect.paused(py, || runtime_plan(py, project, request))?
        }
        Err(error) if error.is_instance_of::<PyException>(py) => {
            let failure = failure(py, &error)?;
            let message: &str = failure["message"].as_str().unwrap_or_default();
            write_stderr(py, &format!("Location plan failed: {message}\n"))?;
            Ok(if group {
                json!({"members": [], "failed": failure})
            } else {
                json!({"failed": failure})
            })
        }
        Err(error) => Err(error),
    }
}

/// The project a plan uses: the one this runtime published, else the one it compiled from the request's published `generation` and that generation's `discovered` sets, compiled once per generation; a request without a generation, such as a clone or janitor preview, compiles nothing here. A request for a generation this runtime hasn't compiled that comes without its sets is refused, as the location has published a newer one since.
fn plan_project<'a, 'py>(
    py: Python<'py>,
    (held, planned): (Option<&'a HeldProject<'py>>, &'a mut PlannedProject<'py>),
    request: &Value,
) -> PyResult<Option<&'a HeldProject<'py>>> {
    let Some(generation) = request["generation"].as_i64().filter(|_| held.is_none()) else {
        return Ok(held);
    };
    if planned.as_ref().map(|(compiled, _)| *compiled) != Some(generation) {
        let sets: DiscoveredSets = match request.get("discovered").filter(|sets| !sets.is_null()) {
            Some(sets) => serde_json::from_value(sets.clone()).map_err(|error| {
                PyValueError::new_err(format!("invalid discovered sets: {error}"))
            })?,
            None => {
                return Err(PyException::new_err(format!(
                    "the location published a newer version than version {generation} while this plan waited; plan again"
                )));
            }
        };
        *planned = None;
        set_discovery_source(DiscoverySource::Saved(sets));
        let directory = Path::new(request["project_dir"].as_str().unwrap_or_default());
        let target: &str = request["target"].as_str().unwrap_or_default();
        *planned = Some((
            generation,
            discovered_target_project(py, (directory, target))?,
        ));
    }
    Ok(planned.as_ref().and_then(|(_, project)| project.as_ref()))
}

/// One plan request's reply: `sqb plan`'s exit code and JSON output, or for a clone or janitor the plan of what it would do, or why it failed; a group member's plan counts the request's `upstream` nodes as built. A `plan_progress` line names each step as it starts.
fn runtime_plan<'py>(
    py: Python<'py>,
    held: Option<&HeldProject<'py>>,
    request: &Value,
) -> PyResult<Value> {
    let _steps = PlanStepListener::enter(report_step);
    let _stop = PlanStopMarker::enter(request["stop_marker"].as_str().map(PathBuf::from));
    let argv: Vec<String> = serde_json::from_value(request["argv"].clone())
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let select: Vec<String> = serde_json::from_value(request["select"].clone()).unwrap_or_default();
    let previews: RunCommand = match request.get("previews") {
        Some(previews) => serde_json::from_value(previews.clone())
            .map_err(|error| PyValueError::new_err(error.to_string()))?,
        None => RunCommand::Build,
    };
    let planned = match previews {
        RunCommand::Clone | RunCommand::Janitor => previewed(py, (&argv, &select), previews),
        _ => build_plan(py, held, request, (argv, &select)),
    };
    Ok(match planned {
        Ok((exit_code, Some(output))) => json!({"exit_code": exit_code, "output": output}),
        Ok((_, None)) => {
            json!({"failed": {"code": PLAN_FAILED_CODE, "message": "the plan printed no JSON", "help": null}})
        }
        Err(error) if error.is_instance_of::<PyException>(py) => {
            let failure = failure(py, &error)?;
            write_stderr(
                py,
                &format!(
                    "Location plan failed: {}\n",
                    failure["message"].as_str().unwrap_or_default()
                ),
            )?;
            json!({"failed": failure})
        }
        Err(error) => return Err(error),
    })
}

/// The parsed arguments of a plan's command line, with its frozen node names selected and `exclude` left out.
fn parsed_args<'py>(
    py: Python<'py>,
    (argv, select, exclude): (&[String], &[String], &[String]),
) -> PyResult<Bound<'py, PyAny>> {
    let argv: Vec<Bound<'_, PyString>> = argv.iter().map(|part| PyString::new(py, part)).collect();
    let args = field(&parse_cli_invocation(py, argv, false)?, "args")?;
    if args.is_none() {
        return Err(PyException::new_err("the plan command line is invalid"));
    }
    if !select.is_empty() {
        args.setattr("select", PyList::new(py, select)?)?;
    }
    if !exclude.is_empty() {
        args.setattr("exclude", PyList::new(py, exclude)?)?;
    }
    Ok(args)
}

/// What a clone or janitor command would do, planned by the command itself without running it, as a plan document.
fn previewed(
    py: Python<'_>,
    (argv, select): (&[String], &[String]),
    previews: RunCommand,
) -> PyResult<(i32, Option<String>)> {
    let args = parsed_args(py, (argv, select, &[]))?;
    let Dispatch::Run(route, None) = command_dispatch(&command_facts(&args)?) else {
        return Err(PyException::new_err("the plan command line is invalid"));
    };
    let request = Invocation::new(&args)?.value(route.arguments[0].source)?;
    let document: Value = if previews == RunCommand::Clone {
        clone_plan_document(py, &request)?
    } else {
        janitor_plan_document(py, &request)?
    };
    Ok((0, Some(document.to_string())))
}

/// Each node's direct upstream keys in the project a generation's plans use, computed once per generation and forgotten when the runtime publishes.
static PLAN_UPSTREAM: Mutex<Option<(i64, Arc<BTreeMap<String, Vec<String>>>)>> = Mutex::new(None);

/// Forget the upstream keys plans computed, as the project they came from is replaced.
pub(super) fn forget_plan_upstream() {
    *PLAN_UPSTREAM.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The excludes a worker's build of the request's frozen `selection` takes, from its project's upstream keys; none without a project or a generation to plan.
fn plan_excludes(held: Option<&HeldProject<'_>>, request: &Value) -> PyResult<Vec<String>> {
    let (Some((discovered, compiled)), Some(generation)) = (held, request["generation"].as_i64())
    else {
        return Ok(Vec::new());
    };
    let selection: BTreeSet<String> = match request.get("selection") {
        Some(selection) => serde_json::from_value(selection.clone())
            .map_err(|error| PyValueError::new_err(error.to_string()))?,
        None => return Ok(Vec::new()),
    };
    let mut cached = PLAN_UPSTREAM.lock().unwrap_or_else(PoisonError::into_inner);
    let upstream = match cached
        .as_ref()
        .filter(|(planned, _)| *planned == generation)
    {
        Some((_, upstream)) => Arc::clone(upstream),
        None => {
            let upstream = Arc::new(compiled_upstream(compiled, discovered)?);
            *cached = Some((generation, Arc::clone(&upstream)));
            upstream
        }
    };
    Ok(frozen_excludes(&selection, &BTreeSet::new(), &upstream))
}

/// `sqb plan` of a build from the request's synced state; a group member's plan counts the request's `upstream` nodes as built.
fn build_plan<'py>(
    py: Python<'py>,
    held: Option<&HeldProject<'py>>,
    request: &Value,
    (mut argv, select): (Vec<String>, &[String]),
) -> PyResult<(i32, Option<String>)> {
    let state: Arc<WarehouseState> = requested_state(&HELD_STATE, request)?;
    let pinned = pinned_plan(py, request)?;
    let upstream: BTreeSet<String> = match request.get("upstream") {
        Some(upstream) => serde_json::from_value(upstream.clone())
            .map_err(|error| PyValueError::new_err(error.to_string()))?,
        None => BTreeSet::new(),
    };
    argv.extend(pinned.flags.clone());
    let exclude: Vec<String> = plan_excludes(held, request)?;
    let planned = || -> PyResult<(i32, Option<String>)> {
        let args = parsed_args(py, (&argv, select, &exclude))?;
        let project = match held {
            Some((discovered, compiled)) => PlanProject::Held {
                discovered,
                compiled,
            },
            None => PlanProject::Compiled,
        };
        with_routed_request(&args, |request| location_plan(request, (project, &state)))
    };
    within_pinned_build(&pinned, || with_group_upstream(upstream, planned))
}

/// A group plan's reply: each member's plan reply in the group's order, planned in turn from one synced state with the work that is the same for each member done once, its members' source freshness checks logged as one line. A `plan_progress` line names each member as it starts, before its steps; a member whose plan raises replies empty, as a plan not produced, and the rest still plan. A group asked to stop plans no further member and replies with the members it planned, which its caller counts as no plan for any member.
fn runtime_group_plan<'py>(
    py: Python<'py>,
    held: Option<&HeldProject<'py>>,
    request: &Value,
) -> PyResult<Value> {
    let members: &[Value] = request["members"].as_array().map_or(&[], Vec::as_slice);
    let shared = [
        "copy",
        "version",
        "generation",
        "consumption",
        "project_dir",
        "target",
        "stop_marker",
    ];
    let _stop = PlanStopMarker::enter(request["stop_marker"].as_str().map(PathBuf::from));
    within_group_plan(|| {
        let mut replies: Vec<Value> = Vec::with_capacity(members.len());
        for (index, member) in members.iter().enumerate() {
            if plan_stop_requested() {
                break;
            }
            let progress = json!({
                "member": index + 1,
                "of": members.len(),
                "job": member["job"],
            });
            py.detach(|| write_progress(&progress))?;
            let mut planned: Value = member.clone();
            for key in shared {
                planned[key] = request[key].clone();
            }
            replies.push(match runtime_plan(py, held, &planned) {
                Ok(reply) => reply,
                Err(error) => {
                    write_stderr(py, &format!("Location plan failed: {error}\n"))?;
                    json!({})
                }
            });
        }
        if let Some(summary) = group_freshness_summary(members.len())? {
            write_stderr(py, &summary)?;
        }
        Ok(json!({"members": replies}))
    })
}

/// Tell the server which planning step has started. A server that stopped reading misses the step, and the plan's reply then fails to write and reports why; any other failure is reported as unraisable, since a step cannot fail the plan.
fn report_step(step: &str) {
    match write_progress(&json!({"step": step})) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            Python::attach(|py| PyErr::from(error).write_unraisable(py, None));
        }
        _ => {}
    }
}

/// Write `progress` as the runtime's `plan_progress` line, which the location reads before the plan's reply.
fn write_progress(progress: &Value) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", json!({PLAN_PROGRESS_KEY: progress}))?;
    stdout.flush()
}

/// A failed plan's `code`, `message` and `help`, as `sqb plan` prints a coded error.
fn failure(py: Python<'_>, error: &PyErr) -> PyResult<Value> {
    let value = error.value(py);
    Ok(json!({
        "code": attribute(value.as_any(), "code")?.unwrap_or_else(|| PLAN_FAILED_CODE.to_owned()),
        "message": attribute(value.as_any(), "message")?.unwrap_or(value.str()?.to_string()),
        "help": attribute(value.as_any(), "help")?,
    }))
}
