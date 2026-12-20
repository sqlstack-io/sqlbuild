//! The manifest of `project` and the optional plan, over `graph` or `upstream_deps`/`downstream_deps`.

use crate::manifest::_helpers::builder::DATETIME_MODULE;
use crate::manifest::_helpers::builder::python_error;
use crate::manifest::_helpers::rows::ProjectRows;
use crate::manifest::_helpers::rows::plan_input;
use crate::manifest::_helpers::rows::project_rows;
use crate::manifest::_helpers::rows::python_hooks;
use crate::manifest::models::NativeManifest;
use std::collections::HashMap;

use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_analysis::manifest::main::build_manifest_json::build_manifest_json;
use sqlbuild_analysis::manifest::models::ManifestInput;
use sqlbuild_host::entries::models::UserCodeHost;
use sqlbuild_python_base::boundary::main::compiler_guard::compiler_guard;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::discovery::main::sources::semantic_document::semantic_document;
use sqlbuild_python_project::graph::models::NativeProjectGraph;
/// The manifest of `project` and the optional plan output over `graph`.
pub fn build_manifest<'py>(
    (project, plan_output, discovered): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
    (project_name, adapter_type): (String, String),
    graph: &Bound<'py, NativeProjectGraph>,
) -> PyResult<Py<NativeManifest>> {
    let py: Python<'py> = project.py();
    let utc: Bound<'_, PyAny> = py.import(DATETIME_MODULE)?.getattr("UTC")?;
    let generated_at: String = py
        .import(DATETIME_MODULE)?
        .getattr("datetime")?
        .call_method1("now", (utc,))?
        .call_method0("isoformat")?
        .extract()?;
    let hook_identities: Bound<'_, PyAny> = host_entry(py, UserCodeHost::BuildHookIdentities)?
        .call1((native_field(project, "hook_functions")?,))?;
    compiler_guard(|| {
        let python_hooks = python_hooks(project, &hook_identities)?;
        let ProjectRows {
            run_id,
            sql_analysis_dialect,
            models,
            sources,
            seeds,
            macros,
            macro_declarations,
            sql_hooks,
        } = project_rows(project)?;
        let mut relations: HashMap<String, String> = HashMap::new();
        let destinations = models
            .iter()
            .map(|model| (&model.name, &model.destination))
            .chain(seeds.iter().map(|seed| (&seed.name, &seed.destination)));
        for (name, destination) in destinations {
            if let Some(relation) = &destination.qualified_name {
                relations.insert(name.clone(), relation.clone());
            }
        }
        for source in &sources {
            let parts = [&source.database, &source.schema, &source.table];
            let relation: Vec<&str> = parts.iter().filter_map(|part| part.as_deref()).collect();
            if !relation.is_empty() {
                relations
                    .entry(source.entry_name.clone())
                    .or_insert_with(|| relation.join("."));
            }
        }
        let semantic: Option<String> = semantic_document(discovered, &relations)?;
        let input: ManifestInput = ManifestInput {
            project_name,
            adapter_type,
            run_id,
            generated_at,
            sql_analysis_dialect,
            models,
            sources,
            seeds,
            macros,
            macro_declarations,
            sql_hooks,
            python_hooks,
            plan: plan_input(plan_output)?,
        };
        let graph = graph.borrow();
        let graph: &ProjectGraph = graph.graph();
        let contents = py
            .detach(|| build_manifest_json(&input, graph))
            .map_err(|error| python_error(error, py))?
            .map(String::into_bytes);
        Py::new(py, NativeManifest { contents, semantic })
    })
}
