//! The planned models and model sinks an end-of-build audit holds back until it passes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::convert::Infallible;

use dagnet_discovery::graph::main::breadth_first_reach::breadth_first_reach;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyStringMethods, PyTuple};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::planner_scope::models::ScopeData;
use sqlbuild_python_project::planner_strategy::constants::END_ATTACHMENT;

const MODEL_RESOURCE: &str = "model";
/// A model sink, held back by an audit that reads its model, since it delivers that table.
const SINK_RESOURCE: &str = "sink";
const ERROR_SEVERITY: &str = "error";

/// Each error-severity end-of-build audit that runs and whose failure counts, by name, with the planned models built from every relation it reads and the sinks delivering one it reads, in execution order; one gating none is left out.
pub(crate) fn audit_gates<'py>(
    audit_entries: &Bound<'py, PyAny>,
    (execution_order, scope): (&[Bound<'py, PyAny>], &ScopeData),
    audits_not_run: &BTreeMap<String, Vec<String>>,
) -> PyResult<Bound<'py, PyDict>> {
    let py = audit_entries.py();
    let gates: Bound<'py, PyDict> = PyDict::new(py);
    let mut gating: Vec<(String, Bound<'py, PyAny>)> = Vec::new();
    for entry in audit_entries.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let name: String = native_field(&entry, "name")?.extract()?;
        if native_field(&entry, "attachment_kind")?.str()?.to_str()? == END_ATTACHMENT
            && native_field(&entry, "severity")?.str()?.to_str()? == ERROR_SEVERITY
            && !native_field(&entry, "ignore_failure")?.is_truthy()?
            && !audits_not_run.contains_key(&name)
        {
            gating.push((name, native_field(&entry, "scope_deps")?));
        }
    }
    if gating.is_empty() {
        return Ok(gates);
    }
    let mut readers: HashMap<String, Vec<String>> = HashMap::new();
    for ((resource_type, name), downstream) in &scope.downstream {
        let reads: &mut Vec<String> = readers
            .entry(format!("{resource_type}:{name}"))
            .or_default();
        reads.extend(
            downstream
                .iter()
                .map(|(resource_type, name)| format!("{resource_type}:{name}")),
        );
    }
    let mut models: Vec<(String, &Bound<'py, PyAny>)> = Vec::new();
    for key in execution_order {
        if [MODEL_RESOURCE, SINK_RESOURCE]
            .contains(&native_field(key, "resource_type")?.str()?.to_str()?)
        {
            models.push((graph_id(key)?, key));
        }
    }
    let mut built_from: HashMap<String, HashSet<String>> = HashMap::new();
    for (name, reads) in gating {
        let mut common: Option<HashSet<String>> = None;
        let mut delivering: Vec<String> = Vec::new();
        for read in reads.try_iter()? {
            let read: String = graph_id(&read?)?;
            delivering.extend(
                readers
                    .get(&read)
                    .into_iter()
                    .flatten()
                    .filter(|id| {
                        id.split_once(':')
                            .is_some_and(|(kind, _)| kind == SINK_RESOURCE)
                    })
                    .cloned(),
            );
            let built: &HashSet<String> = built_from
                .entry(read.clone())
                .or_insert_with(|| descendants(&readers, &read));
            common = Some(match common {
                None => built.clone(),
                Some(common) => common.intersection(built).cloned().collect(),
            });
        }
        let mut common: HashSet<String> = common.unwrap_or_default();
        common.extend(delivering);
        let gated: Vec<&Bound<'py, PyAny>> = models
            .iter()
            .filter(|(id, _)| common.contains(id))
            .map(|(_, key)| *key)
            .collect();
        if !gated.is_empty() {
            gates.set_item(name, PyTuple::new(py, gated)?)?;
        }
    }
    Ok(gates)
}

/// Every node built from `id`, not counting `id` itself.
fn descendants(readers: &HashMap<String, Vec<String>>, id: &str) -> HashSet<String> {
    let Some((start, _)) = readers.get_key_value(id) else {
        return HashSet::new();
    };
    let mut seen: HashSet<&String> = HashSet::new();
    let Ok(()) = breadth_first_reach([start], None, &mut seen, |node| {
        Ok::<_, Infallible>(readers.get(*node).into_iter().flatten())
    });
    seen.into_iter().cloned().collect()
}

/// A plan key's graph id, `resource_type:name`.
fn graph_id(key: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(format!(
        "{}:{}",
        native_field(key, "resource_type")?.str()?,
        native_field(key, "name")?.str()?
    ))
}
