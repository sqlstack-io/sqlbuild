//! What a person's plan of a clone shows: what the clone would do, planned without running it, from the synced copy or live.

use std::sync::Arc;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_planner::planner_warehouse::constants::CLONE_PREVIEW_UNKNOWNS;
use sqlbuild_python_planner::planner_warehouse::models::{PlannerReads, SyncedReads};
use sqlbuild_state::warehouse_state::models::WarehouseState;

use crate::bindings::_helpers::clone::clone_command::{
    Invocation, connected, destination_config, invocation, prepare,
};
use crate::bindings::_helpers::clone::clone_execution::clone_plan_nodes;

/// What one clone request would do, planned without running it: its origin, destination and each relation it would copy or recreate. It changes nothing and plans from the `synced` state when given, opening no connection, with a `synced_copy` section saying when that state synced and what stays unknown until the run, and else reads the warehouse live; its progress goes to stderr.
pub(crate) fn clone_plan_document(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
    synced: Option<Arc<WarehouseState>>,
) -> PyResult<serde_json::Value> {
    let invocation: Invocation<'_> = invocation(py, request, (None, "stderr"))?;
    let (pipeline, synced_copy) = match synced {
        Some(state) => {
            let synced: Arc<SyncedReads> = Arc::new(SyncedReads::new(state, false));
            let reads: Bound<'_, PlannerReads> = Bound::new(py, PlannerReads::new(synced.clone()))?;
            let config: Bound<'_, PyAny> = destination_config(request, &invocation)?;
            let (pipeline, _) = prepare(
                request,
                &invocation,
                (&config, &py.None().into_bound(py)),
                Some(reads),
            )?;
            let copy = serde_json::json!({
                "synced_at": synced.synced_at(),
                "cursor_window_starts": {},
                "unknown_until_run": synced.unknowns_after(&CLONE_PREVIEW_UNKNOWNS),
            });
            (pipeline, Some(copy))
        }
        None => {
            let (pipeline, _) = connected(request, &invocation, |connected| {
                prepare(request, &invocation, connected, None)
            })?;
            (pipeline, None)
        }
    };
    let zero_copy: bool = !native_field(request, "hard_copy")?.is_truthy()?
        && invocation
            .adapter
            .call_method0("supports_zero_copy_clone")?
            .is_truthy()?;
    let mut document = serde_json::json!({
        "command": "clone",
        "from": native_field(request, "origin_target_name")?.extract::<String>()?,
        "to": invocation.destination,
        "nodes": clone_plan_nodes(&pipeline, zero_copy)?,
    });
    if let Some(copy) = synced_copy {
        document["synced_copy"] = copy;
    }
    Ok(document)
}
