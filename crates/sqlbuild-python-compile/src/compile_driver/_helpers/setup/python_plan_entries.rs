//! Display-ready Python plan entries and Python-aware selection warnings of a plan.

use sqlbuild_host::entries::models::UserCodeHost;

use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use std::collections::{BTreeSet, HashMap, VecDeque};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyString, PyTuple};
use pyo3::{IntoPyObjectExt, pyfunction};

use sqlbuild_analysis::python_plan::main::ordered_python_names::ordered_python_names;
use sqlbuild_analysis::python_plan::main::upstream_closure::upstream_closure;

use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_project::graph::main::python_nodes::python_node_graph::python_node_graph;

const SKIPPED_UPSTREAM_CODE: &str = "P501";
const OFF_TARGET_LOADER_CODE: &str = "P502";
/// How many skipped nodes a P502 warning names before it counts the rest.
const NAMED_SKIPS: usize = 3;

/// The Python node kinds and plan phases entries are built from.
pub(crate) struct NodeKinds<'py> {
    asset: Bound<'py, PyAny>,
}

impl<'py> NodeKinds<'py> {
    pub(crate) fn load(py: Python<'py>) -> PyResult<Self> {
        let kinds: Bound<'py, PyAny> = host_entry(py, UserCodeHost::PythonNodeKind)?;
        Ok(Self {
            asset: native_field(&kinds, "ASSET")?,
        })
    }

    /// Whether `kind` is an asset.
    fn runs(&self, kind: &Bound<'py, PyAny>) -> PyResult<bool> {
        kind.eq(&self.asset)
    }
}

/// `python_graph.upstream_deps` as names.
fn upstream_names(graph: &Bound<'_, PyAny>) -> PyResult<HashMap<String, Vec<String>>> {
    let mut upstream: HashMap<String, Vec<String>> = HashMap::new();
    for item in native_field(graph, "upstream_deps")?
        .call_method0("items")?
        .try_iter()?
    {
        let item: Bound<'_, PyAny> = item?;
        let names: Vec<String> = item
            .get_item(1)?
            .try_iter()?
            .map(|name| name?.extract())
            .collect::<PyResult<_>>()?;
        upstream.insert(item.get_item(0)?.extract()?, names);
    }
    Ok(upstream)
}

/// The discovered Python node graph.
pub(crate) fn node_graph<'py>(discovered: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    python_node_graph(discovered)
}

/// Return asset plan entries ordered by lifecycle dependency readiness.
#[pyfunction]
#[pyo3(signature = (**options))]
pub(crate) fn build_python_plan_entries<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "build_python_plan_entries",
        options,
        (
            &["lifecycle_plan", "python_graph"],
            &["previous_identities", "target"],
        ),
    )?;
    let previous: Bound<'py, PyAny> = arguments.value("previous_identities")?;
    let previous: Bound<'py, PyAny> = if previous.is_none() {
        PyDict::new(py).into_any()
    } else {
        previous
    };
    let target: Option<String> = arguments.value("target")?.extract()?;
    plan_entries(
        &arguments.value("lifecycle_plan")?,
        (&arguments.value("python_graph")?, &NodeKinds::load(py)?),
        (&previous, target.as_deref()),
    )
}

/// The entries of the lifecycle's ingress and then read-side assets, each saying why it will not run on `target` when it will not.
pub(crate) fn plan_entries<'py>(
    lifecycle: &Bound<'py, PyAny>,
    (graph, kinds): (&Bound<'py, PyAny>, &NodeKinds<'py>),
    (previous_identities, target): (&Bound<'py, PyAny>, Option<&str>),
) -> PyResult<Bound<'py, PyTuple>> {
    let py: Python<'py> = lifecycle.py();
    let upstream: HashMap<String, Vec<String>> = upstream_names(graph)?;
    let off: HashMap<String, Vec<String>> = off_target(graph, target)?;
    let nodes: Bound<'py, PyAny> = native_field(graph, "nodes_by_name")?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for (attribute, phase) in [
        ("ingress_python_node_names", "PRE_SQL_INGRESS"),
        ("read_side_python_node_names", "READ_SIDE"),
    ] {
        let selected: Vec<String> = native_field(lifecycle, attribute)?
            .try_iter()?
            .map(|name| name?.extract())
            .collect::<PyResult<_>>()?;
        for name in ordered_python_names(&selected, &upstream) {
            let node: Bound<'py, PyAny> = nodes.get_item(name.as_str())?;
            let kind: Bound<'py, PyAny> = native_field(&node, "kind")?;
            if !kinds.runs(&kind)? {
                continue;
            }
            let identity: Bound<'py, PyAny> = native_field(&node, "identity")?;
            let previous: Bound<'py, PyAny> = previous_identity(&identity, previous_identities)?;
            let attribute_or_none = |value: &Bound<'py, PyAny>, name: &str| {
                if value.is_none() {
                    Ok(py.None().into_bound(py))
                } else {
                    native_field(value, name)
                }
            };
            entries.push(new_record_with(
                py,
                RecordId::PythonPlanEntry,
                &[
                    ("name", native_field(&node, "name")?),
                    ("kind", kind),
                    ("phase", enum_member(py, RecordId::PythonRunPhase, phase)?),
                    (
                        "identity_status",
                        identity_status(&identity, previous_identities)?,
                    ),
                    (
                        "current_definition_json",
                        attribute_or_none(&identity, "definition_json")?,
                    ),
                    (
                        "previous_definition_json",
                        attribute_or_none(&previous, "definition")?,
                    ),
                    (
                        "current_metadata_json",
                        attribute_or_none(&identity, "metadata_json")?,
                    ),
                    (
                        "previous_metadata_json",
                        attribute_or_none(&previous, "metadata_json")?,
                    ),
                    ("provider_usages", native_field(&node, "provider_usages")?),
                    (
                        "skip_reason",
                        skip_reason(&name, &off, &upstream).into_bound_py_any(py)?,
                    ),
                ],
            )?);
        }
    }
    PyTuple::new(py, entries)
}

/// Each node of `graph` that declares `targets` without `target`, with those targets.
fn off_target(
    graph: &Bound<'_, PyAny>,
    target: Option<&str>,
) -> PyResult<HashMap<String, Vec<String>>> {
    let mut off: HashMap<String, Vec<String>> = HashMap::new();
    let Some(target) = target else {
        return Ok(off);
    };
    for node in native_field(graph, "nodes")?.try_iter()? {
        let node: Bound<'_, PyAny> = node?;
        let targets: Vec<String> = native_field(&node, "targets")?.extract()?;
        if !targets.is_empty() && !targets.iter().any(|name| name == target) {
            off.insert(native_field(&node, "name")?.extract()?, targets);
        }
    }
    Ok(off)
}

/// Why `name` will not run: it is not on the plan's target, or a node upstream of it is not; `None` when it runs.
fn skip_reason(
    name: &str,
    off: &HashMap<String, Vec<String>>,
    upstream: &HashMap<String, Vec<String>>,
) -> Option<String> {
    if let Some(targets) = off.get(name) {
        return Some(format!("not on this target (only {})", targets.join(", ")));
    }
    let mut held: Vec<String> = upstream_closure(name, upstream);
    held.sort();
    let (root, targets) = held.iter().find_map(|up| Some((up, off.get(up)?)))?;
    Some(format!(
        "skips: upstream {root} is only on {}",
        targets.join(", ")
    ))
}

/// `_previous_identity`: the stored fingerprint of a node's identity, or `None`.
fn previous_identity<'py>(
    identity: &Bound<'py, PyAny>,
    previous_identities: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if identity.is_none() {
        return Ok(identity.clone());
    }
    let key: Bound<'py, PyTuple> = PyTuple::new(
        identity.py(),
        [
            native_field(identity, "node_type")?,
            native_field(identity, "node_name")?,
        ],
    )?;
    mapping_get(previous_identities, key)
}

/// `_identity_status`: whether a node's identity is unknown, new, unchanged or changed.
fn identity_status<'py>(
    identity: &Bound<'py, PyAny>,
    previous_identities: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let statuses: Bound<'py, PyAny> = record_class(identity.py(), RecordId::PythonIdentityStatus)?;
    if identity.is_none() {
        return native_field(&statuses, "UNKNOWN");
    }
    let previous: Bound<'py, PyAny> = previous_identity(identity, previous_identities)?;
    if previous.is_none() {
        return native_field(&statuses, "NEW");
    }
    if native_field(&previous, "version_hash")?.eq(native_field(identity, "version_hash")?)? {
        return native_field(&statuses, "UNCHANGED");
    }
    native_field(&statuses, "CHANGED")
}

/// Warnings for skipped asset deps of planned source loaders.
pub(crate) fn skipped_ingress_warnings<'py>(
    plan_output: &Bound<'py, PyAny>,
    run_selection: &Bound<'py, PyAny>,
    (graph, kinds): (&Bound<'py, PyAny>, &NodeKinds<'py>),
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py: Python<'py> = plan_output.py();
    let mut loaders: Vec<String> = Vec::new();
    for entry in native_field(plan_output, "source_load_entries")?.try_iter()? {
        let loader: String = native_field(&entry?, "loader")?.extract()?;
        if !loaders.contains(&loader) {
            loaders.push(loader);
        }
    }
    loaders.sort();
    let nodes: Bound<'py, PyAny> = native_field(graph, "nodes_by_name")?;
    let selected: Bound<'py, PyAny> = native_field(run_selection, "python_node_names")?;
    let upstream: HashMap<String, Vec<String>> = upstream_names(graph)?;
    let severity: Bound<'py, PyAny> = enum_member(py, RecordId::WarningSeverity, "WARNING")?;
    let mut warnings: Vec<Bound<'py, PyAny>> = Vec::new();
    for loader in loaders {
        if !nodes.contains(loader.as_str())? {
            continue;
        }
        for upstream_name in upstream_closure(&loader, &upstream) {
            if selected.contains(upstream_name.as_str())? {
                continue;
            }
            let kind: Bound<'py, PyAny> =
                native_field(&nodes.get_item(upstream_name.as_str())?, "kind")?;
            if !kinds.runs(&kind)? {
                continue;
            }
            let message: String = format!(
                "Source loader '{loader}' has unselected upstream {} '{upstream_name}'. SQLBuild \
                 will not run it and cannot verify side effects or payload availability; use \
                 +source:{loader} to refresh upstream ingress dependencies.",
                native_field(&kind, "value")?.str()?
            );
            warnings.push(new_record_with(
                py,
                RecordId::PlanWarning,
                &[
                    ("model_name", py.None().into_bound(py)),
                    ("severity", severity.clone()),
                    ("message", PyString::new(py, &message).into_any()),
                    ("code", PyString::new(py, SKIPPED_UPSTREAM_CODE).into_any()),
                ],
            )?);
        }
    }
    Ok(warnings)
}

/// P502 for each loader of the plan not on `target`: it does not run, and the planned SQL nodes downstream of its sources skip.
pub(crate) fn off_target_loader_warnings<'py>(
    plan_output: &Bound<'py, PyAny>,
    graph: &Bound<'py, PyAny>,
    target: Option<&str>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py: Python<'py> = plan_output.py();
    let off: HashMap<String, Vec<String>> = off_target(graph, target)?;
    let mut sources: HashMap<String, Vec<String>> = HashMap::new();
    for entry in native_field(plan_output, "source_load_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let loader: String = native_field(&entry, "loader")?.extract()?;
        if off.contains_key(&loader) {
            sources
                .entry(loader)
                .or_default()
                .push(sql_key_id(&native_field(&entry, "key")?)?);
        }
    }
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let mut downstream: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for item in native_field(plan_output, "upstream_deps")?
        .call_method0("items")?
        .try_iter()?
    {
        let item: Bound<'py, PyAny> = item?;
        let key: Bound<'py, PyAny> = item.get_item(0)?;
        let node: (String, String) = (
            sql_key_id(&key)?,
            native_field(&key, "name")?.str()?.extract()?,
        );
        for upstream in item.get_item(1)?.try_iter()? {
            downstream
                .entry(sql_key_id(&upstream?)?)
                .or_default()
                .push(node.clone());
        }
    }
    let mut planned: BTreeSet<String> = BTreeSet::new();
    for key in native_field(plan_output, "execution_order")?.try_iter()? {
        planned.insert(sql_key_id(&key?)?);
    }
    let severity: Bound<'py, PyAny> = enum_member(py, RecordId::WarningSeverity, "WARNING")?;
    let mut loaders: Vec<(&String, &Vec<String>)> = sources.iter().collect();
    loaders.sort();
    let mut warnings: Vec<Bound<'py, PyAny>> = Vec::new();
    for (loader, roots) in loaders {
        let mut reached: BTreeSet<String> = roots.iter().cloned().collect();
        let mut skipped: BTreeSet<String> = BTreeSet::new();
        let mut queue: VecDeque<String> = roots.iter().cloned().collect();
        while let Some(id) = queue.pop_front() {
            for (next, name) in downstream.get(&id).into_iter().flatten() {
                if reached.insert(next.clone()) {
                    if planned.contains(next) {
                        skipped.insert(name.clone());
                    }
                    queue.push_back(next.clone());
                }
            }
        }
        let mut message: String = format!(
            "Loader '{loader}' is only on {}, so it does not run on {}",
            off[loader].join(", "),
            target.unwrap_or_default()
        );
        if !skipped.is_empty() {
            let named: Vec<&str> = skipped
                .iter()
                .take(NAMED_SKIPS)
                .map(String::as_str)
                .collect();
            let more: String = match skipped.len().saturating_sub(NAMED_SKIPS) {
                0 => String::new(),
                rest => format!(" and {rest} more"),
            };
            message.push_str(&format!(", and {}{more} skip", named.join(", ")));
        }
        message.push('.');
        warnings.push(new_record_with(
            py,
            RecordId::PlanWarning,
            &[
                ("model_name", py.None().into_bound(py)),
                ("severity", severity.clone()),
                ("message", PyString::new(py, &message).into_any()),
                ("code", PyString::new(py, OFF_TARGET_LOADER_CODE).into_any()),
            ],
        )?);
    }
    Ok(warnings)
}

/// A plan key's graph id, `resource_type:name`.
fn sql_key_id(key: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(format!(
        "{}:{}",
        native_field(key, "resource_type")?.str()?,
        native_field(key, "name")?.str()?
    ))
}
