//! Compile declarations.

use crate::graph::models::ProjectSelection;
use crate::project_snapshot::_helpers::snapshot::snapshot_declarations;
use crate::project_snapshot::types::PublishedSettings;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use std::path::Path;

/// Compile declarations.
#[inline]
pub(crate) fn compile_declarations(
    py: Python<'_>,
    input: SnapshotInput,
    ((project_dir, graph, selected), configured): (
        (&Path, &ProjectGraph, &ProjectSelection),
        PublishedSettings<'_, '_>,
    ),
    (inventory, declarations): (&OrchestrationInventory, Vec<Bound<'_, PyAny>>),
) -> PyResult<SnapshotInput> {
    snapshot_declarations::compile_declarations(
        py,
        input,
        ((project_dir, graph, selected), configured),
        (inventory, declarations),
    )
}
