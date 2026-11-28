//! The loads a project compiles, one per sources file that declares one.

use std::collections::HashSet;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyString, PyTuple};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::graph::errors::SelectorError;
use sqlbuild_analysis::node_set_dependencies::models::{GraphNode, NodeSetDependency};
use sqlbuild_discovery::constants::LOAD_DEPENDS_ON_KEY;
use sqlbuild_load::loads::main::load_fingerprint::load_fingerprint;
use sqlbuild_load::loads::main::load_settings::load_settings;
use sqlbuild_load::loads::main::yaml_line::yaml_line;
use sqlbuild_load::loads::models::LoadDeclaration;
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::compile_context::main::delta::delta_unsupported::delta_unsupported;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::compile_driver::main::discovered_loads::discovered_loads;
use sqlbuild_python_front::compile_driver::main::project_load_warehouse::project_load_warehouse;
use sqlbuild_python_front::compile_driver::models::ProjectConfiguration;
use sqlbuild_python_project::graph::main::python_nodes::resolve_load_sets::resolve_load_sets;
use sqlload::column_types::models::Warehouse;

/// The `depends_on` kind naming a source, whose existence a compile with filtered sources can't check.
const SOURCE_DEPENDENCY_KIND: &str = "source";
/// The `depends_on` kind naming a model, which a delta compile checks against the whole project's models.
const MODEL_DEPENDENCY_KIND: &str = "model";
/// The `depends_on` kinds naming one SQL resource, by its graph resource type.
const SQL_DEPENDENCY_KINDS: [&str; 4] = ["model", "source", "seed", "load"];
/// The `depends_on` kinds naming a set of nodes, reduced to the set's end nodes.
const SET_DEPENDENCY_KINDS: [&str; 2] = ["job", "tag"];
/// The Python node kinds a load's `depends_on` entry names, with the discovered functions of each.
const PYTHON_DEPENDENCY_KINDS: [(&str, &str); 2] =
    [("asset", "asset_functions"), ("loader", "loader_functions")];

/// `load`'s settings as SQLLoad reads them in `warehouse`, with its sources' column types.
fn sqlload_settings<'py>(
    py: Python<'py>,
    (load, warehouse): (&LoadDeclaration, Warehouse),
) -> PyResult<Bound<'py, PyAny>> {
    let value: serde_json::Value = serde_json::to_value(
        load_settings(load, warehouse).map_err(|problem| PyValueError::new_err(problem.message))?,
    )
    .map_err(|error| PyValueError::new_err(error.to_string()))?;
    json_value_to_python(py, &value)
}

/// Every `kind:name` a load's `depends_on` entry can name: the project's models, sources, seeds and loads, and its assets and loaders.
fn dependable<'py>(
    (discovered, fields): (&Bound<'py, PyAny>, &Bound<'py, PyDict>),
    loads: &[String],
) -> PyResult<HashSet<String>> {
    let mut names: HashSet<String> = loads.iter().map(|name| format!("load:{name}")).collect();
    for (kind, collection) in [
        ("model", "models"),
        ("source", "sources"),
        ("seed", "seeds"),
    ] {
        let Some(resources) = fields.get_item(collection)? else {
            continue;
        };
        for resource in resources.try_iter()? {
            let name: String = native_field(&resource?, "name")?.extract()?;
            names.insert(format!("{kind}:{name}"));
        }
    }
    for (kind, collection) in PYTHON_DEPENDENCY_KINDS {
        for function in native_field(discovered, collection)?.try_iter()? {
            let name: String = native_field(&function?, "name")?.extract()?;
            names.insert(format!("{kind}:{name}"));
        }
    }
    Ok(names)
}

/// The D006 refusing `load`'s `depends_on` with `message`, at the file and line that declares it.
fn refused(file: &Bound<'_, PyAny>, message: &str) -> PyResult<PyErr> {
    let shown: String = native_field(file, "file_path")?.str()?.to_string();
    let contents: String = native_field(file, "contents")?.extract()?;
    let line: String = match yaml_line(&contents, &[LOAD_DEPENDS_ON_KEY.to_owned()]) {
        Ok(Some(line)) => format!(":{line}"),
        Ok(None) | Err(_) => String::new(),
    };
    Ok(new_error(
        file.py(),
        ErrorId::SourceParse,
        &format!("{shown}{line} {message}"),
        (None, None),
    ))
}

/// The `job:` and `tag:` entries of `entries`, in order, as set dependencies.
fn set_dependencies(entries: &[String]) -> Vec<NodeSetDependency> {
    entries
        .iter()
        .filter_map(|entry| entry.split_once(':'))
        .filter(|(kind, _)| SET_DEPENDENCY_KINDS.contains(kind))
        .map(|(kind, name)| NodeSetDependency {
            kind: kind.to_owned(),
            name: name.to_owned(),
            exclude: None,
        })
        .collect()
}

/// A `CompiledObjectKey` record for the graph key `(kind, name)`.
fn object_key<'py>(py: Python<'py>, (kind, name): &ObjectKey) -> PyResult<Bound<'py, PyAny>> {
    new_record_with(
        py,
        RecordId::CompiledObjectKey,
        &[
            (
                "resource_type",
                enum_member(
                    py,
                    RecordId::CompiledResourceType,
                    &kind.to_ascii_uppercase(),
                )?,
            ),
            ("name", PyString::new(py, name).into_any()),
        ],
    )
}

/// `load`'s `depends_on` entries as SQL resource keys and Python node names, refusing one that names nothing; `sets` holds the end nodes of its `job:` and `tag:` entries, in order.
fn load_dependencies<'py>(
    file: &Bound<'py, PyAny>,
    (load, entries): (&str, &[String]),
    (dependable, sets): (&HashSet<String>, Result<Vec<Vec<GraphNode>>, SelectorError>),
) -> PyResult<(Vec<Bound<'py, PyAny>>, Vec<String>)> {
    let py: Python<'py> = file.py();
    let mut sets = match sets {
        Ok(sets) => sets.into_iter(),
        Err(error) => {
            let help: String = error
                .help
                .map(|help| format!("; {help}"))
                .unwrap_or_default();
            return Err(refused(file, &format!("{}{help}", error.message))?);
        }
    };
    let delta = injection();
    let sources_filtered: bool = delta
        .as_ref()
        .is_some_and(|delta| delta.source_names.is_some());
    let (mut sql, mut python): (Vec<ObjectKey>, Vec<String>) = (Vec::new(), Vec::new());
    let mut add = |node: GraphNode| match node {
        GraphNode::Sql(key) if !sql.contains(&key) => sql.push(key),
        GraphNode::Python(name) if !python.contains(&name) => python.push(name),
        GraphNode::Sql(_) | GraphNode::Python(_) => {}
    };
    for entry in entries {
        let (kind, name) = entry.split_once(':').unwrap_or((entry, ""));
        if SET_DEPENDENCY_KINDS.contains(&kind) {
            sets.next().into_iter().flatten().for_each(&mut add);
            continue;
        }
        let skipped_source: bool = kind == SOURCE_DEPENDENCY_KIND && sources_filtered;
        let delta_model: bool = kind == MODEL_DEPENDENCY_KIND
            && delta
                .as_ref()
                .is_some_and(|delta| delta.model_names.iter().any(|model| model == name));
        if !dependable.contains(entry) && !skipped_source && !delta_model {
            return Err(refused(
                file,
                &format!(
                    "load '{load}': {LOAD_DEPENDS_ON_KEY} entry '{entry}' names no {kind} \
                     '{name}' in the project"
                ),
            )?);
        }
        add(if SQL_DEPENDENCY_KINDS.contains(&kind) {
            GraphNode::Sql((kind.to_owned(), name.to_owned()))
        } else {
            GraphNode::Python(name.to_owned())
        });
    }
    let keys: Vec<Bound<'py, PyAny>> = sql
        .iter()
        .map(|key| object_key(py, key))
        .collect::<PyResult<_>>()?;
    Ok((keys, python))
}

/// A `CompiledLoad` for each load the discovered source files declare, in file order.
pub(crate) fn compiled_loads<'py>(
    discovered: &Bound<'py, PyAny>,
    fields: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyTuple>> {
    let py: Python<'py> = discovered.py();
    let mut loads: Vec<Bound<'py, PyAny>> = Vec::new();
    let declared = discovered_loads(&native_field(discovered, "source_files")?)?;
    if declared.is_empty() {
        return PyTuple::new(py, loads);
    }
    let names: Vec<String> = declared.iter().map(|(_, load)| load.name.clone()).collect();
    let set_loads: Vec<(String, Vec<NodeSetDependency>)> = declared
        .iter()
        .map(|(_, load)| (load.name.clone(), set_dependencies(&load.depends_on)))
        .collect();
    let mut set_ends = if set_loads.iter().any(|(_, sets)| !sets.is_empty()) {
        if injection().is_some() {
            return Err(delta_unsupported(
                "a load's job: or tag: depends_on needs the whole project's nodes",
            ));
        }
        resolve_load_sets((discovered, fields), &set_loads)?
    } else {
        Vec::new()
    }
    .into_iter();
    let dependable: HashSet<String> = if declared.iter().all(|(_, load)| load.depends_on.is_empty())
    {
        HashSet::new()
    } else {
        dependable((discovered, fields), &names)?
    };
    let (project_dir, project_config, local_config) = (
        native_field(discovered, "project_dir")?,
        native_field(discovered, "project_config")?,
        native_field(discovered, "local_config")?,
    );
    let warehouse: Warehouse = project_load_warehouse(&ProjectConfiguration {
        project_dir: &project_dir,
        project_config: &project_config,
        local_config: &local_config,
    })?
    .map_err(PyValueError::new_err)?;
    for (file, declaration) in declared {
        let name: Bound<'py, PyAny> = PyString::new(py, &declaration.name).into_any();
        let key: Bound<'py, PyAny> = new_record_with(
            py,
            RecordId::CompiledObjectKey,
            &[
                (
                    "resource_type",
                    enum_member(py, RecordId::CompiledResourceType, "LOAD")?,
                ),
                ("name", name.clone()),
            ],
        )?;
        let sources: Vec<&str> = declaration
            .sources
            .iter()
            .map(|source| source.name.as_str())
            .collect();
        let (deps, python_deps) = load_dependencies(
            &file,
            (&declaration.name, &declaration.depends_on),
            (
                &dependable,
                set_ends.next().unwrap_or_else(|| Ok(Vec::new())),
            ),
        )?;
        loads.push(new_record_with(
            py,
            RecordId::CompiledLoad,
            &[
                ("key", key),
                ("name", name),
                ("relative_path", native_field(&file, "relative_path")?),
                ("settings", sqlload_settings(py, (&declaration, warehouse))?),
                ("sources", PyTuple::new(py, sources)?.into_any()),
                (
                    "depends_on",
                    PyTuple::new(py, &declaration.depends_on)?.into_any(),
                ),
                ("deps", PyTuple::new(py, deps)?.into_any()),
                ("python_deps", PyTuple::new(py, python_deps)?.into_any()),
                (
                    "fingerprint",
                    PyString::new(py, &load_fingerprint(&declaration)).into_any(),
                ),
            ],
        )?);
    }
    PyTuple::new(py, loads)
}
