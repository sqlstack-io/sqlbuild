//! Register the builder functions and classes.

use crate::manifest::main::build_manifest::build_manifest;
use crate::manifest::models::NativeManifest;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::boundary::models::Request;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;
use sqlbuild_python_project::graph::main::project::native_graph_from_edges::native_graph_from_edges;
use sqlbuild_python_project::graph::models::NativeProjectGraph;

/// Register the builder functions and classes.
pub fn register_builder(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(build_manifest_keywords_entry, module)?],
    )?;
    module.add_class::<NativeManifest>()
}

/// The manifest of `project` and the optional plan, over `graph` or `upstream_deps`/`downstream_deps`.
#[python_entry("build_manifest", request)]
fn build_manifest_keywords(request: Request<'_, '_>) -> PyResult<Py<NativeManifest>> {
    let py: Python<'_> = request.py();
    let project: Bound<'_, PyAny> = request.get("project")?;
    let plan_output: Bound<'_, PyAny> = request
        .optional("plan_output")?
        .unwrap_or_else(|| py.None().into_bound(py));
    let project_name: String = request.get("project_name")?.extract()?;
    let adapter_type: String = request.get("adapter_type")?.extract()?;
    let graph: Bound<'_, NativeProjectGraph> = match request.optional("graph")? {
        Some(graph) if !graph.is_none() => graph.cast_into()?,
        _ => Bound::new(
            py,
            native_graph_from_edges(
                &request.get("upstream_deps")?,
                &request.get("downstream_deps")?,
            )?,
        )?,
    };
    build_manifest(
        (
            &project,
            &plan_output,
            &project.py().None().into_bound(project.py()),
        ),
        (project_name, adapter_type),
        &graph,
    )
}
