//! Planning-time source freshness: observe, compare with latest state and map downstream impact.

use crate::freshness::constants::PREVIEW_MESSAGE;
use std::collections::HashSet;

use dagnet_planner::plan::main::propagate_invalidation::propagate_invalidation;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet, PySet, PySetMethods, PyTuple};
use sqlbuild_analysis::planner_identity::constants::{MODEL_RESOURCE, SOURCE_RESOURCE};
use sqlbuild_host::entries::models::AdapterHost;
use sqlbuild_state::freshness::main::configuration_error::configuration_error;

use crate::freshness::_helpers::exception_types::SourceFreshnessObservationError;
use crate::freshness::_helpers::observation::observation_record;
use crate::freshness::_helpers::observation::observation_source;
use crate::freshness::_helpers::observation::observe_adapter_batch;
use crate::freshness::_helpers::observation::observe_configured;
use crate::freshness::_helpers::observation::strategy;
use crate::freshness::_helpers::observation::unknown;
use crate::freshness::_helpers::support::text;
use crate::freshness::models::Observer;
use crate::planner_warehouse::main::reads::is_refused_access::is_refused_access;
use crate::planner_warehouse::models::PlannerReads;
use crate::planner_warehouse::models::Read;
use crate::planner_warehouse::models::StateHistoryRead;
use dagnet_discovery::graph::models::KeyedGraph;
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::main::fields::mapping_get_or::mapping_get_or;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::state_rows::main::event_rows::age_policy::age_policy;
use sqlbuild_python_front::state_rows::main::event_rows::equivalent::equivalent;
use sqlbuild_python_project::planner_scope::main::scope_data::scope_data;

const ADAPTER_STRATEGY: &str = "adapter";
const NO_CONFIG_MESSAGE: &str = "no freshness config and adapter metadata unavailable";

/// The message of an adapter, freshness observation or preview access error, if it is one.
fn handled_message<'py>(py: Python<'py>, error: &PyErr) -> PyResult<Option<Bound<'py, PyAny>>> {
    if is_refused_access(py, error) {
        return Ok(Some(text(py, PREVIEW_MESSAGE)));
    }
    let value: Bound<'py, PyAny> = error.value(py).clone().into_any();
    if value.is_instance(&host_entry(py, AdapterHost::AdapterUserError)?)? {
        return native_field(&value, "message").map(Some);
    }
    if error.is_instance_of::<SourceFreshnessObservationError>(py) {
        return Ok(Some(value.str()?.into_any()));
    }
    Ok(None)
}

fn freshness_strategy_is_adapter(source: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(strategy(source)?.as_deref() == Some(ADAPTER_STRATEGY))
}

/// Latest previous records by identity across the state schemas, newest observation winning.
fn previous_records<'py>(
    reads: &Bound<'py, PlannerReads>,
    (database, schemas, exists_by_schema): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    source_names: Option<&[String]>,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = reads.py();
    let merged: Bound<'py, PyDict> = PyDict::new(py);
    for schema in schemas.try_iter()? {
        let schema: Bound<'py, PyAny> = schema?;
        let exists: bool = mapping_get_or(exists_by_schema, &schema, false)?.is_truthy()?;
        let Read::Known(previous) = reads.get().reads().state_history(
            py,
            StateHistoryRead::SourceFreshness {
                location: (database, &schema),
                table_exists: exists,
                source_names,
            },
        )?
        else {
            continue;
        };
        for (identity, candidate) in native_field(&previous, "records")?.cast::<PyDict>()?.iter() {
            let replace: bool = match merged.get_item(&identity)? {
                None => true,
                Some(current) => native_field(&candidate, "observed_at")?
                    .gt(native_field(&current, "observed_at")?)?,
            };
            if replace {
                merged.set_item(identity, candidate)?;
            }
        }
    }
    Ok(merged)
}

/// Records sorted by `str(record.identity)`, stably.
fn sorted_by_identity<'py>(
    records: impl Iterator<Item = Bound<'py, PyAny>>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut keyed: Vec<(String, Bound<'py, PyAny>)> = records
        .map(|record| Ok((native_field(&record, "identity")?.str()?.extract()?, record)))
        .collect::<PyResult<_>>()?;
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(keyed.into_iter().map(|(_, record)| record).collect())
}

fn sorted_dict<'py>(py: Python<'py>, items: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let mut keyed: Vec<(String, Bound<'py, PyAny>)> = items
        .iter()
        .map(|(name, value)| Ok((name.extract()?, value)))
        .collect::<PyResult<_>>()?;
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    let sorted: Bound<'py, PyDict> = PyDict::new(py);
    for (name, value) in keyed {
        sorted.set_item(name, value)?;
    }
    Ok(sorted)
}

/// The adapter batch, or every source unknown with the batch failure's message.
fn adapter_batch<'py>(
    observer: &Observer<'py>,
    sources: &[Bound<'py, PyAny>],
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = observer.reads.py();
    let error: PyErr = match observe_adapter_batch(observer, sources) {
        Ok(batch) => return Ok(batch),
        Err(error) => error,
    };
    let Some(message) = handled_message(py, &error)? else {
        return Err(error);
    };
    let unknown_sources: Bound<'py, PyDict> = PyDict::new(py);
    for source in sources {
        let name: Bound<'py, PyAny> = native_field(source, "name")?;
        unknown_sources.set_item(&name, unknown(&name, ("ERROR", message.clone()))?)?;
    }
    new_record_with(
        py,
        RecordId::AdapterSourceFreshnessBatch,
        &[("unknown", unknown_sources.into_any())],
    )
}

/// Observe direct source freshness and compare it to latest append-only state.
#[pyfunction]
#[pyo3(signature = (**options))]
pub(crate) fn build_direct_source_freshness_planning_result<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "build_direct_source_freshness_planning_result",
        options,
        (
            &[
                "dialect",
                "reads",
                "sources",
                "state_database",
                "state_schemas",
                "observed_at",
                "run_id",
                "render_qualified_name",
                "state_table_exists_by_schema",
            ],
            &["filter_previous_to_sources"],
        ),
    )?;
    let observer: Observer<'py> = Observer {
        dialect: Dialect::passed(arguments.value("dialect")?)?,
        reads: PlannerReads::passed(arguments.value("reads")?)?,
        observed_at: arguments.value("observed_at")?,
    };
    let run_id: Bound<'py, PyAny> = arguments.value("run_id")?;
    let sources: Vec<Bound<'py, PyAny>> = arguments
        .value("sources")?
        .try_iter()?
        .collect::<PyResult<_>>()?;
    observe_plan(
        (observer, sources),
        run_id,
        arguments.value("filter_previous_to_sources")?.is_truthy()?,
        (
            &arguments.value("state_database")?,
            &arguments.value("state_schemas")?,
            &arguments.value("state_table_exists_by_schema")?,
        ),
    )
}

pub(crate) fn observe_plan<'py>(
    (observer, sources): (Observer<'py>, Vec<Bound<'py, PyAny>>),
    run_id: Bound<'py, PyAny>,
    filter_previous: bool,
    state: (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyAny>> {
    let py = observer.reads.py();
    let source_names: Option<Vec<String>> = if filter_previous {
        let mut names: Vec<String> = sources
            .iter()
            .map(|source| native_field(source, "name")?.extract())
            .collect::<PyResult<_>>()?;
        names.sort();
        Some(names)
    } else {
        None
    };
    let previous = previous_records(&observer.reads, state, source_names.as_deref())?;
    let unknown_sources: Bound<'py, PyDict> = PyDict::new(py);
    let observed_sources: Bound<'py, PyDict> = PyDict::new(py);
    let mut adapter_sources: Vec<Bound<'py, PyAny>> = Vec::new();
    for source in &sources {
        if native_field(source, "managed")?.is_truthy()? {
            continue;
        }
        let name: Bound<'py, PyAny> = native_field(source, "name")?;
        let Some(observed) = observation_source(&observer.dialect, source)? else {
            unknown_sources.set_item(
                &name,
                unknown(&name, ("NO_FRESHNESS_CONFIG", text(py, NO_CONFIG_MESSAGE)))?,
            )?;
            continue;
        };
        observed_sources.set_item(&name, &observed)?;
        if freshness_strategy_is_adapter(&observed)? {
            adapter_sources.push(observed);
        }
    }
    let batch: Bound<'py, PyAny> = adapter_batch(&observer, &adapter_sources)?;
    unknown_sources.update(native_field(&batch, "unknown")?.cast()?)?;
    let observations: Bound<'py, PyAny> = native_field(&batch, "observations")?;
    let mut observed_records: Vec<Bound<'py, PyAny>> = Vec::new();
    let changed: Bound<'py, PySet> = PySet::empty(py)?;
    let unchanged: Bound<'py, PySet> = PySet::empty(py)?;
    let age_statuses: Bound<'py, PyDict> = PyDict::new(py);
    for (name, source) in observed_sources.iter() {
        let observation: Bound<'py, PyAny> = if freshness_strategy_is_adapter(&source)? {
            let observation: Bound<'py, PyAny> = mapping_get(&observations, &name)?;
            if observation.is_none() {
                continue;
            }
            observation
        } else {
            match observe_configured(&observer, &source) {
                Ok(observation) => observation,
                Err(error) => {
                    let Some(message) = handled_message(py, &error)? else {
                        return Err(error);
                    };
                    let is_observation_error: bool = !error
                        .value(py)
                        .is_instance(&host_entry(py, AdapterHost::AdapterUserError)?)?;
                    if is_observation_error && configuration_error(&message.extract::<String>()?) {
                        return Err(error);
                    }
                    unknown_sources.set_item(&name, unknown(&name, ("ERROR", message))?)?;
                    continue;
                }
            }
        };
        let record: Bound<'py, PyAny> = observation_record(&observation, &source, &run_id)?;
        observed_records.push(record.clone());
        let freshness: Bound<'py, PyAny> = native_field(&source, "freshness")?;
        let (policy, lag_tolerance) = if freshness.is_none() {
            (py.None().into_bound(py), None)
        } else {
            (
                native_field(&freshness, "age_policy")?,
                native_field(&freshness, "lag_tolerance")?.extract::<Option<String>>()?,
            )
        };
        let identity: Bound<'py, PyAny> = native_field(&record, "identity")?;
        if let Some(status) = age_policy(
            &policy,
            &native_field(&observation, "data_version")?,
            &native_field(&observation, "observed_at")?,
        )? {
            age_statuses.set_item(&identity, status)?;
        }
        match previous.get_item(&identity)? {
            None => changed.add(&identity)?,
            Some(previous_record) => {
                if equivalent(&previous_record, &record, lag_tolerance.as_deref())? {
                    unchanged.add(&identity)?;
                } else {
                    changed.add(&identity)?;
                }
            }
        }
    }
    let unknown_names: Bound<'py, PyDict> = sorted_dict(py, &unknown_sources)?;
    new_record_with(
        py,
        RecordId::DirectSourceFreshnessPlanningResult,
        &[
            (
                "observed_records",
                PyTuple::new(py, sorted_by_identity(observed_records.into_iter())?)?.into_any(),
            ),
            (
                "previous_records",
                PyTuple::new(py, sorted_by_identity(previous.values().into_iter())?)?.into_any(),
            ),
            ("changed_identities", frozen(&changed)?),
            ("unchanged_identities", frozen(&unchanged)?),
            (
                "unknown_source_names",
                PyTuple::new(py, unknown_names.keys())?.into_any(),
            ),
            ("unknown_sources", unknown_names.into_any()),
            ("age_statuses", age_statuses.into_any()),
        ],
    )
}

/// `frozenset(items)`, keeping CPython's copied set layout and iteration order.
fn frozen<'py>(items: &Bound<'py, PySet>) -> PyResult<Bound<'py, PyAny>> {
    items.py().get_type::<PyFrozenSet>().call1((items,))
}

/// The models downstream of source `source_name`; none when the scope has no such source.
fn downstream_models(source_name: String, graph: &KeyedGraph<ObjectKey>) -> HashSet<String> {
    let key = (SOURCE_RESOURCE.to_owned(), source_name);
    let Some(&start) = graph.index.get(&key) else {
        return HashSet::new();
    };
    propagate_invalidation(&graph.graph, &[start])
        .into_iter()
        .map(|node| &graph.keys[node])
        .filter(|key| key.0 == MODEL_RESOURCE)
        .map(|key| key.1.clone())
        .collect()
}

/// Map changed and unknown source freshness roots to downstream model names.
pub(crate) fn propagation<'py>(
    source_freshness: &Bound<'py, PyAny>,
    scope: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = scope.py();
    let scope = scope_data(scope)?;
    let graph = KeyedGraph::from_downstream(&scope.downstream);
    let changed: Bound<'py, PyDict> = PyDict::new(py);
    let unknown_sources: Bound<'py, PyDict> = PyDict::new(py);
    let errors: Bound<'py, PyDict> = PyDict::new(py);
    let mut stale: HashSet<String> = HashSet::new();
    let mut blocked: HashSet<String> = HashSet::new();
    for identity in native_field(source_freshness, "changed_identities")?.try_iter()? {
        let identity: Bound<'py, PyAny> = identity?;
        let models = downstream_models(native_field(&identity, "source_name")?.extract()?, &graph);
        stale.extend(models.iter().cloned());
        changed.set_item(identity, PyFrozenSet::new(py, models)?)?;
    }
    for name in native_field(source_freshness, "unknown_source_names")?.try_iter()? {
        let name: Bound<'py, PyAny> = name?;
        let models = downstream_models(name.extract()?, &graph);
        stale.extend(models.iter().cloned());
        unknown_sources.set_item(name, PyFrozenSet::new(py, models)?)?;
    }
    let error_status: Bound<'py, PyAny> =
        enum_member(py, RecordId::SourceFreshnessAgeStatus, "ERROR")?;
    for (identity, status) in native_field(source_freshness, "age_statuses")?
        .cast::<PyDict>()?
        .iter()
    {
        if status.ne(&error_status)? {
            continue;
        }
        let models = downstream_models(native_field(&identity, "source_name")?.extract()?, &graph);
        blocked.extend(models.iter().cloned());
        errors.set_item(identity, PyFrozenSet::new(py, models)?)?;
    }
    new_record_with(
        py,
        RecordId::DirectSourceFreshnessPropagationResult,
        &[
            ("changed_source_model_names", changed.into_any()),
            ("unknown_source_model_names", unknown_sources.into_any()),
            ("error_source_model_names", errors.into_any()),
            ("stale_model_names", PyFrozenSet::new(py, stale)?.into_any()),
            (
                "blocked_model_names",
                PyFrozenSet::new(py, blocked)?.into_any(),
            ),
        ],
    )
}
