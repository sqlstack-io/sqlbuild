//! The source texts a changed Python node's identity diffs compare.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyList, PyListMethods};
use sqlbuild_python_base::boundary::main::text_item::text_item;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

const DEPENDENCY_HEADER_SEPARATOR: &str = " :: ";
const DEPENDENCY_HEADER_FALLBACK: &str = "dependency";
const HEADER_FIELDS: [&str; 3] = ["source_path", "module", "qualname"];

/// The JSON object a recorded identity holds, or `None` when it is missing or not an object.
fn json_object<'py>(raw_json: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyDict>>> {
    let py: Python<'py> = raw_json.py();
    if raw_json.is_none() {
        return Ok(None);
    }
    let json: Bound<'py, PyModule> = py.import("json")?;
    let payload: Bound<'py, PyAny> = match json.call_method1("loads", (raw_json,)) {
        Ok(payload) => payload,
        Err(error) if error.is_instance(py, &native_field(&json, "JSONDecodeError")?) => {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let Ok(payload) = payload.cast_into::<PyDict>() else {
        return Ok(None);
    };
    Ok(Some(payload))
}

/// The recorded definition's `source_text`.
pub(crate) fn definition_source_text(raw_json: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    match json_object(raw_json)? {
        Some(payload) => text_item(&payload, "source_text"),
        None => Ok(None),
    }
}

/// Each dependency's source under a `# path :: module :: qualname` header, sorted by that header.
pub(crate) fn dependency_source_text(raw_json: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    let Some(payload) = json_object(raw_json)? else {
        return Ok(None);
    };
    let Some(dependencies) = payload.get_item("dependencies")? else {
        return Ok(None);
    };
    let Ok(dependencies) = dependencies.cast::<PyList>() else {
        return Ok(None);
    };
    let mut keyed: Vec<([String; 3], Option<Bound<'_, PyDict>>)> = Vec::new();
    for dependency in dependencies.iter() {
        let Ok(dependency) = dependency.cast_into::<PyDict>() else {
            keyed.push((Default::default(), None));
            continue;
        };
        let mut key: [String; 3] = Default::default();
        for (slot, field) in key.iter_mut().zip(HEADER_FIELDS) {
            *slot = text_item(&dependency, field)?.unwrap_or_default();
        }
        keyed.push((key, Some(dependency)));
    }
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    let mut blocks: Vec<String> = Vec::new();
    for (key, dependency) in keyed {
        let Some(dependency) = dependency else {
            continue;
        };
        let Some(source_text) = text_item(&dependency, "source_text")? else {
            continue;
        };
        let parts: Vec<&str> = key
            .iter()
            .map(String::as_str)
            .filter(|part| !part.is_empty())
            .collect();
        let header: String = if parts.is_empty() {
            DEPENDENCY_HEADER_FALLBACK.to_owned()
        } else {
            parts.join(DEPENDENCY_HEADER_SEPARATOR)
        };
        blocks.push(format!("# {header}\n{source_text}"));
    }
    Ok(Some(blocks.join("\n\n")))
}

/// Each recorded dependency's source text by its source path, or `None` when none is recorded.
fn sources_by_path(
    raw_json: &Bound<'_, PyAny>,
) -> PyResult<Option<std::collections::BTreeMap<String, String>>> {
    let Some(payload) = json_object(raw_json)? else {
        return Ok(None);
    };
    let Some(dependencies) = payload.get_item("dependencies")? else {
        return Ok(None);
    };
    let Ok(dependencies) = dependencies.cast::<PyList>() else {
        return Ok(None);
    };
    let mut sources: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for dependency in dependencies.iter() {
        let Ok(dependency) = dependency.cast_into::<PyDict>() else {
            continue;
        };
        let path: String = text_item(&dependency, "source_path")?.unwrap_or_default();
        let source: String = text_item(&dependency, "source_text")?.unwrap_or_default();
        let entry: &mut String = sources.entry(path).or_default();
        entry.push_str(&source);
    }
    Ok(Some(sources))
}

/// The modules whose code changed a node, as `module <path>` or `imported module <path>`.
pub(crate) fn changed_modules(entry: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let (Some(previous), Some(current)) = (
        sources_by_path(&native_field(entry, "previous_metadata_json")?)?,
        sources_by_path(&native_field(entry, "current_metadata_json")?)?,
    ) else {
        return Ok(Vec::new());
    };
    let own: Option<String> = match json_object(&native_field(entry, "current_definition_json")?)? {
        Some(payload) => text_item(&payload, "source_path")?,
        None => None,
    };
    let label = |path: &str| -> String {
        if own.as_deref() == Some(path) {
            format!("module {path}")
        } else {
            format!("imported module {path}")
        }
    };
    let mut changes: Vec<String> = Vec::new();
    for (path, source) in &current {
        match previous.get(path) {
            None => changes.push(format!("{} added", label(path))),
            Some(before) if before != source => changes.push(label(path)),
            Some(_) => {}
        }
    }
    for path in previous.keys().filter(|path| !current.contains_key(*path)) {
        changes.push(format!("{} removed", label(path)));
    }
    Ok(changes)
}
