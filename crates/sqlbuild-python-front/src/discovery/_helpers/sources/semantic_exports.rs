//! The pieces of a model generated from a semantic view's export: the relations SQLMetric plans it over, its text, and why it can't be generated.

use std::collections::HashMap;
use std::path::Path;

use crate::discovery::_helpers::failures::raised::{discovery_error, failure_error};
use crate::discovery::_helpers::project::project_files::model_record;
use crate::discovery::_helpers::records::model_file_record::DiscoveredPaths;
use crate::discovery::constants::{EXPORT_ADAPTERS, EXPORT_TAG, SEMANTIC_DOCUMENT_PATH};
use crate::discovery::models::NativeModelFile;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use sqlbuild_core::full_compile::constants::SEMANTIC_EXPORTS;
use sqlbuild_discovery::model_files::main::parse_model_text::parse_model_text;
use sqlbuild_discovery::model_files::models::{DiscoveredModelFile, ModelFileOptions};
use sqlbuild_discovery::semantic_files::models::{Declared, SemanticFiles, ViewEntry};
use sqlbuild_python_base::compile_context::main::delta::delta_unsupported::delta_unsupported;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlmetric::diagnostics::models::Diagnostic;
use sqlmetric::diagnostics::types::Severity;
use sqlmetric::ir::types::Materialization;
use sqlmetric::planner::models::PlannedExport;
use sqlmetric::project::models::LoadedProject;

/// The views of `declared` that declare an export; fails when some do and `adapter` is not DuckDB, and in a delta compile asks for a full one, since SQLMetric plans an export over every model.
pub(crate) fn exported_views<'a>(
    py: Python<'_>,
    declared: &'a SemanticFiles,
    adapter: &str,
) -> PyResult<Vec<&'a Declared<ViewEntry>>> {
    let exported: Vec<&Declared<ViewEntry>> = declared
        .views
        .iter()
        .filter(|view| view.entry.export.is_some())
        .collect();
    let Some(first) = exported.first() else {
        return Ok(exported);
    };
    if !EXPORT_ADAPTERS.contains(&adapter) {
        return Err(declaration_error(
            py,
            format!(
                "{}: semantic view '{}' declares an export, which SQLBuild builds only on DuckDB, not {adapter}",
                first.path, first.name
            ),
        ));
    }
    if injection().is_some() {
        return Err(delta_unsupported(SEMANTIC_EXPORTS));
    }
    Ok(exported)
}

/// Each model's relation as `__ref("<model>")` and each seed's as `__seed("<seed>")`, so the SQL SQLMetric plans over them depends on them like any model's.
pub(crate) fn reference_relations(
    models: &[Py<NativeModelFile>],
    seed_files: &Bound<'_, PyAny>,
) -> PyResult<HashMap<String, String>> {
    let mut relations: HashMap<String, String> = HashMap::new();
    for model in models {
        if let Some(texts) = model.get().paths.texts.as_ref() {
            relations.insert(texts.name.clone(), format!("__ref(\"{}\")", texts.name));
        }
    }
    for seed in seed_files.try_iter()? {
        let name: String =
            native_field(&native_field(&seed?, "relative_path")?, "stem")?.extract()?;
        relations.insert(name.clone(), format!("__seed(\"{name}\")"));
    }
    Ok(relations)
}

/// The semantic layer SQLMetric reads from `text`; fails on any error SQLMetric reports about it, or when its time spine is not a model or seed, which an export could not depend on.
pub(crate) fn loaded_semantics(py: Python<'_>, text: &str) -> PyResult<LoadedProject> {
    let loaded: LoadedProject = sqlmetric::read_sqlbuild(text, Path::new(SEMANTIC_DOCUMENT_PATH))
        .map_err(|error| declaration_error(py, error.to_string()))?;
    let diagnostics: Vec<Diagnostic> = sqlmetric::project_diagnostics(&loaded);
    if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Err(declaration_error(
            py,
            sqlmetric::render_diagnostics(&diagnostics),
        ));
    }
    if let Some(spine) = &loaded.project.time_spine
        && !(spine.relation.starts_with("__ref(") || spine.relation.starts_with("__seed("))
    {
        return Err(declaration_error(
            py,
            format!(
                "semantic views declare exports, which need the time spine '{}' to be a model or seed",
                spine.relation
            ),
        ));
    }
    Ok(loaded)
}

/// The model record of each export of `exported`, planned over `loaded`, found under `project_dir`.
pub(crate) fn export_models<'py>(
    py: Python<'py>,
    (loaded, models): (&LoadedProject, &[Py<NativeModelFile>]),
    exported: &[&Declared<ViewEntry>],
    (project_dir, options): (&Bound<'py, PyAny>, &ModelFileOptions),
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let root: String = project_dir.str()?.extract()?;
    let mut generated: Vec<Bound<'py, PyAny>> = Vec::with_capacity(exported.len());
    for view in exported {
        let record = export_model((py, &root), (loaded, models), view, options)?;
        generated.push(record.into_bound(py));
    }
    Ok(generated)
}

/// The model record of `view`'s export, planned by SQLMetric over `loaded`, found at `<root>/<semantic file>/<view>.sql`; fails when SQLMetric refuses the export or a model of `models` already has the view's name.
fn export_model(
    (py, root): (Python<'_>, &str),
    (loaded, models): (&LoadedProject, &[Py<NativeModelFile>]),
    view: &Declared<ViewEntry>,
    options: &ModelFileOptions,
) -> PyResult<Py<PyAny>> {
    let planned: PlannedExport =
        sqlmetric::plan_export(&loaded.project, &view.name).map_err(|diagnostics| {
            declaration_error(py, sqlmetric::render_diagnostics(&diagnostics))
        })?;
    refuse_unnamable(py, view)?;
    refuse_taken_name(py, models, view)?;
    let relative_path: String = format!("{}/{}.sql", view.path, view.name);
    let model: DiscoveredModelFile =
        parse_model_text(&relative_path, model_text(view, &planned), options)
            .map_err(|failure| failure_error(py, failure))?;
    let paths = DiscoveredPaths::Native(relative_path.clone(), format!("{root}/{relative_path}"));
    model_record(py, model, paths, options.extract_implicit_alias_columns)?
}

/// The model file SQLBuild builds for `view`'s export: its header, then the query SQLMetric planned.
fn model_text(view: &Declared<ViewEntry>, planned: &PlannedExport) -> String {
    let materialized: &str = match planned.materialized {
        Materialization::Table => "table",
        Materialization::View => "view",
    };
    let schema: String = view
        .entry
        .export
        .as_ref()
        .and_then(|export| export.schema.as_deref())
        .map(|schema| format!("  schema {schema},\n"))
        .unwrap_or_default();
    let description: String =
        format!("Generated from metric view {} in {}.", view.name, view.path).replace('\'', "''");
    format!(
        "MODEL (\n  description '{description}',\n  materialized {materialized},\n{schema}  tags [\"{EXPORT_TAG}\"],\n);\n\n{}\n",
        planned.query.sql
    )
}

/// Fails when `view`'s name or export schema is not a plain identifier, which the generated model's file name and header need.
fn refuse_unnamable(py: Python<'_>, view: &Declared<ViewEntry>) -> PyResult<()> {
    let schema: Option<&str> = view
        .entry
        .export
        .as_ref()
        .and_then(|export| export.schema.as_deref());
    for (what, name) in [
        ("name", Some(view.name.as_str())),
        ("export schema", schema),
    ] {
        let Some(name) = name else {
            continue;
        };
        let mut characters = name.chars();
        let plain: bool = characters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && characters.all(|character| character.is_ascii_alphanumeric() || character == '_');
        if !plain {
            return Err(declaration_error(
                py,
                format!(
                    "{}: semantic view '{}' exports a model, so its {what} '{name}' must be letters, digits and underscores, not starting with a digit",
                    view.path, view.name
                ),
            ));
        }
    }
    Ok(())
}

/// Fails when a model of `models` already has `view`'s name, naming both.
fn refuse_taken_name(
    py: Python<'_>,
    models: &[Py<NativeModelFile>],
    view: &Declared<ViewEntry>,
) -> PyResult<()> {
    let taken = models
        .iter()
        .filter_map(|model| model.get().paths.texts.as_ref())
        .find(|texts| texts.name == view.name);
    let Some(texts) = taken else {
        return Ok(());
    };
    Err(discovery_error(
        py,
        "conflict",
        format!(
            "{}: semantic view '{}' exports model '{}', which {} already defines",
            view.path, view.name, view.name, texts.posix_path
        ),
        Some("rename the semantic view, or the model".to_owned()),
    ))
}

/// A `DeclarationParseError` with `message`.
pub(crate) fn declaration_error(py: Python<'_>, message: String) -> PyErr {
    discovery_error(py, "declaration", message, None)
}
