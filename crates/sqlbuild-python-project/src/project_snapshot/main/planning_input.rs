//! What planning a job group reads from a compiled project, and what its publication snapshot starts from.

use std::path::Path;

use pyo3::prelude::{Bound, Py, PyAny, PyRef, PyResult};
use sqlbuild_orchestration::snapshots::models::SnapshotInput;

use crate::compiled_views::models::NativeProjectView;
use crate::graph::models::{NativeProjectGraph, ProjectSelection};
use crate::project_snapshot::_helpers::snapshot::snapshot_planning;

/// The snapshot `metadata_json` describes, with the project's nodes and, when `declared`, its orchestration declarations, importing its calendar and sensor modules only when `imports`; with the lineage graph and selection a publication goes on to read. Planning a job group needs no Python declaration, so a local group build never imports project code.
pub fn planning_input<'py>(
    project: &PyRef<'py, NativeProjectView>,
    metadata_json: &str,
    project_dir: &Path,
    discovery: (&Bound<'py, PyAny>, (bool, bool)),
) -> PyResult<(SnapshotInput, Py<NativeProjectGraph>, ProjectSelection)> {
    snapshot_planning::planning_input(project, metadata_json, project_dir, discovery)
}
