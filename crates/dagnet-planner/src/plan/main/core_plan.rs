//! `core_plan`: Stage 1, what a change invalidates and the waves the selected nodes run in.

use crate::plan::main::finalize_waves::finalize_waves;
use crate::plan::main::propagate_invalidation::propagate_invalidation;
use crate::plan::models::{CorePlan, Cycle, Graph};

/// The core plan of the `selected` nodes after the `changed` nodes changed, or the selected nodes a cycle leaves over.
pub fn core_plan(graph: &Graph, selected: &[bool], changed: &[usize]) -> Result<CorePlan, Cycle> {
    Ok(CorePlan {
        waves: finalize_waves(graph, selected)?,
        invalidated: propagate_invalidation(graph, changed),
    })
}
