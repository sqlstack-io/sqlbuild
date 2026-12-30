//! Infer the columns that held `ctx.columns(ref=...)` reads wait for, from the models rendered so far.

use std::collections::{HashMap, HashSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyBool, PyDictMethods, PyFrozenSet};
use sqlbuild_python_base::compile_context::main::delta::capture::capture;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::render::types::InferredColumns;

use crate::analysis_session::main::session_outcome_analysis::session_outcome_analysis;
use crate::compile_driver::_helpers::assembly::assembly_analysis::{
    AnalysisContext, analysis_context, model_stem,
};
use crate::compile_driver::_helpers::stages::assembly::AssemblyRequest;

/// The reference kind of a model reference.
const MODEL_REFERENCE_KIND: &str = "ref";

/// Each target's inferred columns or why it has none; `unvalidated` also analyses unvalidated models.
pub(crate) fn infer_targets<'py>(
    inputs: &Bound<'py, PyAny>,
    (inference_profile, (rich_lineage, unvalidated)): (&Bound<'py, PyAny>, (bool, bool)),
    targets: &[String],
) -> PyResult<HashMap<String, InferredColumns>> {
    let py: Python<'py> = inputs.py();
    let rendered: HashMap<String, Vec<String>> = model_references(inputs)?;
    let mut ready: Vec<&String> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    for target in targets {
        if let Some(upstream) = upstream_of(target, &rendered)
            && !ready.contains(&target)
        {
            ready.push(target);
            names.extend(upstream);
        }
    }
    let mut inferred: HashMap<String, InferredColumns> = HashMap::new();
    if ready.is_empty() {
        return Ok(inferred);
    }
    let request: AssemblyRequest = AssemblyRequest {
        inputs: inputs.clone().unbind(),
        inference_profile: inference_profile.clone().unbind(),
        skip_column_inference: PyBool::new(py, false).to_owned().into_any().unbind(),
        column_lineage_mode: enum_member(
            py,
            RecordId::ColumnLineageMode,
            if rich_lineage { "RICH" } else { "FAST" },
        )?
        .unbind(),
        analysis_cache_dir: native_field(inputs, "compile_cache_dir")?.unbind(),
        analysis_model_names: PyFrozenSet::new(py, &names)?.into_any().unbind(),
        infer_unvalidated: unvalidated,
        stop: None,
    };
    capture(|capture| capture.inferred_inputs.extend(names.iter().cloned()));
    let context: AnalysisContext<'py> = analysis_context(py, &request)?;
    for target in ready {
        inferred.insert(target.clone(), target_columns(&context, target)?);
    }
    Ok(inferred)
}

/// Each rendered model's name with the models it references.
fn model_references(inputs: &Bound<'_, PyAny>) -> PyResult<HashMap<String, Vec<String>>> {
    let mut rendered: HashMap<String, Vec<String>> = HashMap::new();
    for model in native_field(inputs, "model_inputs")?.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        let mut references: Vec<String> = Vec::new();
        for reference in native_field(&model, "references")?.try_iter()? {
            let reference: Bound<'_, PyAny> = reference?;
            let kind: String = native_field(&reference, "ref_kind")?.str()?.extract()?;
            if kind == MODEL_REFERENCE_KIND {
                references.push(native_field(&reference, "ref_name")?.extract()?);
            }
        }
        rendered.insert(model_stem(&model)?.extract()?, references);
    }
    Ok(rendered)
}

/// `target` and every model upstream of it, or `None` while one of them is not rendered yet.
fn upstream_of(target: &str, rendered: &HashMap<String, Vec<String>>) -> Option<HashSet<String>> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut pending: Vec<&str> = vec![target];
    while let Some(name) = pending.pop() {
        if !seen.insert(name.to_owned()) {
            continue;
        }
        pending.extend(rendered.get(name)?.iter().map(String::as_str));
    }
    Some(seen)
}

/// `target`'s inferred `(name, type)` columns from `context`'s analysis, or why it has none.
fn target_columns(context: &AnalysisContext<'_>, target: &str) -> PyResult<InferredColumns> {
    let Some(analyses) = &context.analyses else {
        return Ok(Err("SQL analysis is off for this compile".to_owned()));
    };
    let (Some(position), Some(session)) = (analyses.positions.get_item(target)?, &analyses.session)
    else {
        return Ok(Err("its SQL is not analysed".to_owned()));
    };
    let py: Python<'_> = position.py();
    let analysis: Bound<'_, PyAny> =
        session_outcome_analysis(session.as_any(), &position, py.None().into_bound(py))?;
    let outcome: Bound<'_, PyAny> = native_field(&analysis, "polyglot_analysis")?;
    let columns: Bound<'_, PyAny> = native_field(&outcome, "columns")?;
    if !native_field(&outcome, "analysis_succeeded")?.is_truthy()? || columns.is_none() {
        return Ok(Err("its SQL could not be analysed".to_owned()));
    }
    if native_field(&outcome, "has_star")?.is_truthy()?
        && !native_field(&outcome, "star_resolved")?.is_truthy()?
    {
        return Ok(Err(
            "it selects columns compile cannot list, such as `*` from a relation whose columns are not known"
                .to_owned(),
        ));
    }
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for column in columns.try_iter()? {
        let column: Bound<'_, PyAny> = column?;
        let column_type: Bound<'_, PyAny> = native_field(&column, "type")?;
        found.push((
            native_field(&column, "name")?.extract()?,
            if column_type.is_none() {
                None
            } else {
                Some(column_type.str()?.extract()?)
            },
        ));
    }
    Ok(Ok(found))
}
