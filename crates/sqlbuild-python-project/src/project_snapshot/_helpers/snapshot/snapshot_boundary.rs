//! Discovery files and authored test payloads remain the Python host's boundary.

use crate::project_snapshot::_helpers::snapshot::relative_path::relative_path;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlbuild_orchestration::snapshots::models::SnapshotNode;

use crate::compiled_project::main::plain_value::plain_value;
use crate::compiled_project::models::NativeCompiledProject;
use crate::compiled_views::models::NativeProjectView;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::destination;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::insert_node;
use crate::resource_views::models::NativeCompiledSeed;
use crate::resource_views::types::SeedViews;
use sqlbuild_python_base::records::main::fields::field::field;

/// Read only declared metadata fields, never callable attributes or connection settings.
pub(crate) fn metadata(value: &Bound<'_, PyAny>, names: &[&str]) -> PyResult<Value> {
    let mut result = Map::new();
    for name in names {
        result.insert((*name).into(), plain_value(&field(value, name)?)?);
    }
    Ok(Value::Object(result))
}

/// Source locations are local compiler diagnostics, not relocatable column metadata.
pub(crate) fn columns(value: &Bound<'_, PyAny>) -> PyResult<Vec<Value>> {
    value
        .try_iter()?
        .map(|column| {
            metadata(
                &column?,
                &["name", "type", "nullable", "description", "meta"],
            )
        })
        .collect()
}

/// The node keys a SQL test reads, each of its `scope_deps`, sorted. They are published as `reads`, not `deps`: a test is no execution dependent of what it reads, so the server's graph walks must not follow them.
fn scope_keys(test: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let mut keys: Vec<String> = Vec::new();
    for dep in field(test, "scope_deps")?.try_iter()? {
        let dep = dep?;
        let resource_type: String = field(&dep, "resource_type")?.str()?.extract()?;
        let name: String = field(&dep, "name")?.extract()?;
        keys.push(format!("{resource_type}:{name}"));
    }
    keys.sort_unstable();
    keys.dedup();
    Ok(keys)
}

fn file_digest(value: &Bound<'_, PyAny>) -> PyResult<String> {
    let path: PathBuf = field(value, "file_path")?.extract()?;
    value.py().detach(|| {
        let mut file = File::open(path)?;
        let mut hash = Sha256::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let length = file.read(&mut buffer)?;
            if length == 0 {
                return Ok(format!("{:x}", hash.finalize()));
            }
            hash.update(&buffer[..length]);
        }
    })
}

pub(crate) fn boundary_nodes(
    py: Python<'_>,
    project: &NativeProjectView,
    owner: &NativeCompiledProject,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    let seed_views = project.seeds(py);
    for (seed, view) in owner.seeds().iter().zip(seed_views.bind(py).try_iter()?) {
        let effective = view?
            .cast::<NativeCompiledSeed>()?
            .get()
            .current_destination(py)?;
        let parts = seed.parts();
        let seed_file = parts.seed_file.bind(py);
        nodes = insert_node(
            nodes,
            format!("seed:{}", seed.name),
            SnapshotNode {
                kind: "seed".into(),
                definition: json!({
                    "name": seed.name,
                    "path": relative_path(seed_file)?,
                    "content_hash": file_digest(seed_file)?,
                    "destination": destination(&effective),
                    "schema": metadata(parts.schema_entry.bind(py), &[
                        "tags", "description", "meta", "csv_settings",
                    ])?,
                    "columns": columns(&field(parts.schema_entry.bind(py), "columns")?)?,
                }),
                raw_sql: None,
                compiled_sql: None,
                python_source: None,
            },
        )?;
    }
    for (kind, objects, names, publishes_reads) in [
        (
            "sql_test",
            project.sql_tests(py),
            ["mode", "payload", "parameter_schema", "parameter_values"].as_slice(),
            true,
        ),
        (
            "sql_scenario",
            project.sql_scenarios(py),
            ["authored_ctes", "expected_ctes", "assertion_ctes"].as_slice(),
            false,
        ),
    ] {
        for item in objects.bind(py).try_iter()? {
            let item = item?;
            let key = field(&item, "key")?;
            let name: String = field(&key, "name")?.extract()?;
            let resource_type: String = field(&key, "resource_type")?.str()?.extract()?;
            let mut definition = json!({"name": name, "test": metadata(&item, names)?});
            if publishes_reads {
                definition["reads"] = json!(scope_keys(&item)?);
            }
            nodes = insert_node(
                nodes,
                format!("{resource_type}:{name}"),
                SnapshotNode {
                    kind: kind.into(),
                    definition,
                    raw_sql: None,
                    compiled_sql: Some(field(&item, "sql_body")?.extract()?),
                    python_source: None,
                },
            )?;
        }
    }
    let mut python_sources: Vec<(String, (String, PathBuf))> =
        project.python_execution_inputs().into_iter().collect();
    for (kind, objects) in [
        ("loader", project.loader_functions(py)),
        ("hook", project.hook_functions(py)),
        ("materialization", project.materialization_files(py)),
    ] {
        for item in objects.bind(py).try_iter()? {
            let item = item?;
            let name: String = field(&item, "name")?.extract()?;
            let path: PathBuf = field(&item, "file_path")?.extract()?;
            python_sources.push((format!("{kind}:{name}"), (relative_path(&item)?, path)));
        }
    }
    for (key, (relative, path)) in python_sources {
        let (kind, name) = key
            .split_once(':')
            .ok_or_else(|| PyValueError::new_err("invalid Python execution input identity"))?;
        let source = py.detach(|| std::fs::read_to_string(path))?;
        nodes = insert_node(
            nodes,
            key.clone(),
            SnapshotNode {
                kind: kind.into(),
                definition: json!({"name": name, "path": relative}),
                raw_sql: None,
                compiled_sql: None,
                python_source: Some(source),
            },
        )?;
    }
    for item in project.sql_hook_files(py).bind(py).try_iter()? {
        let item = item?;
        let name: String = field(&item, "name")?.extract()?;
        nodes = insert_node(
            nodes,
            format!("sql_hook:{name}"),
            SnapshotNode {
                kind: "sql_hook".into(),
                definition: json!({"name": name, "path": relative_path(&item)?}),
                raw_sql: Some(field(&item, "contents")?.extract()?),
                compiled_sql: Some(field(&item, "sql_body")?.extract()?),
                python_source: None,
            },
        )?;
    }
    let macros = project.loaded_macros(py);
    for (key, item) in macros.bind(py).cast::<PyDict>()?.iter() {
        let name: String = key.extract()?;
        nodes = insert_node(
            nodes,
            format!("macro:{name}"),
            SnapshotNode {
                kind: "macro".into(),
                definition: json!({"name": name, "path": relative_path(&item)?}),
                raw_sql: None,
                compiled_sql: None,
                python_source: Some(field(&item, "raw_source")?.extract()?),
            },
        )?;
    }
    Ok(nodes)
}
