//! The attached-audit gate edges and hook-read edges of one project, in Python's order, built once per group plan.

use crate::graph::models::NativeProjectGraph;
use crate::group_plan::constants::EXECUTION_GATE_EDGE_BUILDS;
use crate::group_plan::main::group_gate_edges::group_gate_edges;
use crate::references::_helpers::explicit_references::gate_row;
use crate::references::_helpers::explicit_references::hook_row;
use crate::references::_helpers::reference_facts::{ProjectFacts, project_facts};
use crate::references::models::GateRow;
use crate::references::models::HookRow;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_analysis::explicit_references::main::execution_gate_edges::execution_gate_edges;
use sqlbuild_analysis::explicit_references::models::{ExecutionGateEdges, ExecutionGateRequest};
use sqlbuild_python_base::compile_driver::main::count_stage::count_stage;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The attached-audit gate edges and hook-read edges of one project, in Python's order.
pub fn native_execution_gate_edges(
    project: &Bound<'_, PyAny>,
) -> PyResult<(Vec<GateRow>, Vec<HookRow>)> {
    let lineage: Bound<'_, NativeProjectGraph> =
        native_field(project, "lineage_graph")?.cast_into()?;
    group_gate_edges(lineage.get().id(), || {
        count_stage(project.py(), EXECUTION_GATE_EDGE_BUILDS, 1)?;
        let facts: ProjectFacts = project_facts(project, false)?;
        let edges: ExecutionGateEdges = execution_gate_edges(&ExecutionGateRequest {
            resources: facts.resources,
            models: facts.models,
            audits: facts.audits,
            hooks: facts.hooks,
        });
        Ok((
            edges.audit_gates.into_iter().map(gate_row).collect(),
            edges.hook_reads.into_iter().map(hook_row).collect(),
        ))
    })
}
