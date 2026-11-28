//! The loads a project compiles, one per sources file that declares one.

use std::collections::HashSet;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyString, PyTuple};
use sqlbuild_discovery::constants::LOAD_DEPENDS_ON_KEY;
use sqlbuild_load::loads::main::load_fingerprint::load_fingerprint;
use sqlbuild_load::loads::main::load_settings::load_settings;
use sqlbuild_load::loads::main::yaml_line::yaml_line;
use sqlbuild_load::loads::models::LoadDeclaration;
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::compile_driver::main::discovered_loads::discovered_loads;
use sqlbuild_python_front::compile_driver::main::project_load_warehouse::project_load_warehouse;
use sqlbuild_python_front::compile_driver::models::ProjectConfiguration;
use sqlload::column_types::models::Warehouse;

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

/// The SQL resource types a load's `depends_on` entry kind names, as `CompiledResourceType` members.
const SQL_DEPENDENCY_KINDS: [(&str, &str); 4] = [
    ("model", "MODEL"),
    ("source", "SOURCE"),
    ("seed", "SEED"),
    ("load", "LOAD"),
];
/// The Python node kinds a load's `depends_on` entry names, with the discovered functions of each.
const PYTHON_DEPENDENCY_KINDS: [(&str, &str); 2] =
    [("asset", "asset_functions"), ("loader", "loader_functions")];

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

/// The D006 refusing `entry` of `load`'s `depends_on`, at the file and line that declares it.
fn unresolved(file: &Bound<'_, PyAny>, (load, entry): (&str, &str)) -> PyResult<PyErr> {
    let shown: String = native_field(file, "file_path")?.str()?.to_string();
    let contents: String = native_field(file, "contents")?.extract()?;
    let line: String = match yaml_line(&contents, &[LOAD_DEPENDS_ON_KEY.to_owned()]) {
        Ok(Some(line)) => format!(":{line}"),
        Ok(None) | Err(_) => String::new(),
    };
    let (kind, name) = entry.split_once(':').unwrap_or((entry, ""));
    Ok(new_error(
        file.py(),
        ErrorId::SourceParse,
        &format!(
            "{shown}{line} load '{load}': {LOAD_DEPENDS_ON_KEY} entry '{entry}' names no {kind} \
             '{name}' in the project"
        ),
        (None, None),
    ))
}

/// `load`'s `depends_on` entries as SQL resource keys and Python node names, refusing one that names nothing.
fn load_dependencies<'py>(
    file: &Bound<'py, PyAny>,
    (load, entries): (&str, &[String]),
    dependable: &HashSet<String>,
) -> PyResult<(Vec<Bound<'py, PyAny>>, Vec<String>)> {
    let py: Python<'py> = file.py();
    let sources_filtered: bool = injection().is_some_and(|delta| delta.source_names.is_some());
    let (mut sql, mut python): (Vec<Bound<'py, PyAny>>, Vec<String>) = (Vec::new(), Vec::new());
    for entry in entries {
        let (kind, name) = entry.split_once(':').unwrap_or((entry, ""));
        let skipped_source: bool = kind == "source" && sources_filtered;
        if !dependable.contains(entry) && !skipped_source {
            return Err(unresolved(file, (load, entry))?);
        }
        if let Some((_, resource_type)) = SQL_DEPENDENCY_KINDS
            .iter()
            .find(|(sql_kind, _)| *sql_kind == kind)
        {
            sql.push(new_record_with(
                py,
                RecordId::CompiledObjectKey,
                &[
                    (
                        "resource_type",
                        enum_member(py, RecordId::CompiledResourceType, resource_type)?,
                    ),
                    ("name", PyString::new(py, name).into_any()),
                ],
            )?);
        } else {
            python.push(name.to_owned());
        }
    }
    Ok((sql, python))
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
            &dependable,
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
