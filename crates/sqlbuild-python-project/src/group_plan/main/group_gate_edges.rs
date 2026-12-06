//! A project's gate edges, built once per group plan.

use std::rc::Rc;

use pyo3::prelude::PyResult;
use uuid::Uuid;

use crate::group_plan::_helpers::group_memo::GROUP_PLAN;
use crate::references::types::ExecutionGates;

/// The gate edges of the project whose lineage graph is `graph`, as the running group plan built them, building them with `build` the first time; built each time outside a group plan.
pub fn group_gate_edges(
    graph: Uuid,
    build: impl FnOnce() -> PyResult<ExecutionGates>,
) -> PyResult<ExecutionGates> {
    let held: Option<Rc<ExecutionGates>> = GROUP_PLAN.with(|shared| {
        let shared = shared.borrow();
        let found = shared
            .as_ref()?
            .gate_edges
            .iter()
            .find(|(id, _)| *id == graph);
        found.map(|(_, edges)| Rc::clone(edges))
    });
    if let Some(edges) = held {
        return Ok((*edges).clone());
    }
    let edges: ExecutionGates = build()?;
    GROUP_PLAN.with(|shared| {
        if let Some(shared) = shared.borrow_mut().as_mut() {
            shared.gate_edges.push((graph, Rc::new(edges.clone())));
        }
    });
    Ok(edges)
}
