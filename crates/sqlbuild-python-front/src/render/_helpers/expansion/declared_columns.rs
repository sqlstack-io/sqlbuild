//! The declared columns `ctx.columns` returns for one source or model.

use std::collections::{HashMap, HashSet};

use once_cell::sync::OnceCell;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDictMethods, PyTuple};
use sqlbuild_analysis::sql_macros::constants::MACRO_COLUMNS_CODE;
use sqlbuild_core::full_compile::constants::{COLUMNS_INFERRED_CHANGED, COLUMNS_OUTSIDE_DELTA};
use sqlbuild_core::full_compile::models::FullCompile;
use sqlbuild_discovery::model_files::main::header_column_types::header_column_types;
use sqlbuild_discovery::model_files::models::HeaderColumnTypes;
use sqlbuild_python_base::compile_context::constants::MODEL_READ_KIND;
use sqlbuild_python_base::compile_context::main::delta::capture::capture;
use sqlbuild_python_base::compile_context::main::delta::delta_unsupported::delta_unsupported;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use sqlbuild_python_base::compile_context::models::DeltaInjection;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::models::NativeRecord;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_render::macro_calls::models::MacroCallEvent;

use crate::discovery::models::NativeModelFile;
use crate::model_config::main::model_nodes::enforced_contract_models::enforced_contract_models;
use crate::render::main::declarations::public_model_schema_index::public_model_schema_index;
use crate::render::models::{
    ColumnInference, ColumnsRefusal, DeclaredColumnCatalog, NativeMacroExpansion,
};
use crate::render::types::{DeclaredColumn, InferredColumns};

/// How to give `ctx.columns` a model's columns without inferring them.
const ENFORCED_COLUMNS_HELP: &str =
    "declare every column of the model under `contract enforced` in its MODEL header";
/// The macro context field holding the project's `DeclaredColumnCatalog`, or `None`.
pub(crate) const COLUMN_CATALOG_FIELD: &str = "_column_catalog";

/// `ctx.columns`: the target's declared `(name, type)` pairs, or its coded refusal.
pub(crate) fn read_declared_columns<'py>(
    expansion: &NativeMacroExpansion,
    py: Python<'py>,
    (kind, name): (&str, &str),
) -> PyResult<Bound<'py, PyTuple>> {
    note_columns_read(expansion, kind, name);
    let catalog: Bound<'py, PyAny> =
        native_field(expansion.macro_context.bind(py), COLUMN_CATALOG_FIELD)?;
    let found: Result<Vec<DeclaredColumn>, ColumnsRefusal> = if catalog.is_none() {
        Err(refusal(
            "it is not available outside a project compile".to_owned(),
            "call ctx.columns from a project macro while compiling the project",
        ))
    } else {
        let catalog: Bound<'py, DeclaredColumnCatalog> = catalog.cast_into()?;
        match declared_columns(expansion, catalog.get(), py, (kind, name))? {
            Err(refused) if refused.unknown => match injection() {
                Some(delta) => Ok(stored_columns(&delta, kind, name)?),
                None => Err(refused),
            },
            found => found,
        }
    };
    let read: Option<Vec<DeclaredColumn>> = match &found {
        Ok(columns) => Some(columns.clone()),
        Err(_refused) => None,
    };
    capture(|capture| {
        capture
            .column_reads
            .insert((kind.to_owned(), name.to_owned()), read);
    });
    match found {
        Ok(columns) => column_tuple(py, &columns),
        Err(refused) => Err(new_error(
            py,
            ErrorId::CompileInput,
            &format!(
                "ctx.columns in '{}': {}",
                expansion.file_label, refused.message
            ),
            (Some(MACRO_COLUMNS_CODE), Some(&refused.help)),
        )),
    }
}

/// What the stored compile read for a target this delta does not discover, or the fallback.
fn stored_columns(delta: &DeltaInjection, kind: &str, name: &str) -> PyResult<Vec<DeclaredColumn>> {
    match delta.column_reads.get(&(kind.to_owned(), name.to_owned())) {
        Some(Some(columns)) => Ok(columns.clone()),
        _ => Err(delta_unsupported(FullCompile {
            reason: COLUMNS_OUTSIDE_DELTA,
            detail: Some(format!("{kind} {name}")),
        })),
    }
}

/// Record a declared-columns read in the macro call: never stored, and replayed from the memo.
pub(crate) fn note_columns_read(expansion: &NativeMacroExpansion, kind: &str, name: &str) {
    let mut facts = expansion.facts.borrow_mut();
    facts.block_store();
    facts.note_event(MacroCallEvent::ColumnsRead {
        kind: kind.to_owned(),
        name: name.to_owned(),
    });
}

/// The target's declared columns in declaration order, or why there are none to return.
fn declared_columns(
    expansion: &NativeMacroExpansion,
    catalog: &DeclaredColumnCatalog,
    py: Python<'_>,
    (kind, name): (&str, &str),
) -> PyResult<Result<Vec<DeclaredColumn>, ColumnsRefusal>> {
    if kind == MODEL_READ_KIND {
        model_columns(expansion, catalog, py, name)
    } else {
        source_columns(catalog, py, name)
    }
}

fn source_columns(
    catalog: &DeclaredColumnCatalog,
    py: Python<'_>,
    name: &str,
) -> PyResult<Result<Vec<DeclaredColumn>, ColumnsRefusal>> {
    let sources = catalog
        .sources
        .get_or_try_init(|| source_index(catalog.discovered.bind(py).as_any()))?;
    Ok(match sources.get(name) {
        None => Err(unknown("source", name)),
        Some(columns) if columns.is_empty() => {
            Err(undeclared("source", name, &format!("source:{name}")))
        }
        Some(columns) => Ok(columns.clone()),
    })
}

/// The model's columns: declared, inferred with declared types, or refused; a later wave's never replay.
fn model_columns(
    expansion: &NativeMacroExpansion,
    catalog: &DeclaredColumnCatalog,
    py: Python<'_>,
    name: &str,
) -> PyResult<Result<Vec<DeclaredColumn>, ColumnsRefusal>> {
    let declared: Result<Vec<DeclaredColumn>, ColumnsRefusal> =
        declared_model_columns(catalog, py, name)?;
    let open: bool = match &declared {
        Ok(_) => !catalog
            .enforced
            .get_or_try_init(|| {
                enforced_index(
                    catalog.discovered.bind(py).as_any(),
                    expansion.macro_context.bind(py),
                )
            })?
            .contains(name),
        Err(_) => false,
    };
    let wants_inference: bool = match &declared {
        Ok(columns) => open || columns.iter().any(|(_, column_type)| column_type.is_none()),
        Err(refused) => refused.inferable,
    };
    if !wants_inference {
        return Ok(declared);
    }
    let inference = catalog
        .inference
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (inferred, settled): (Option<&InferredColumns>, bool) = match &*inference {
        ColumnInference::Off if open => return Ok(Err(open_refusal(name, None))),
        ColumnInference::Off => return Ok(declared),
        ColumnInference::Holding(_) if injection().is_some() => {
            return Err(delta_unsupported(FullCompile {
                reason: COLUMNS_INFERRED_CHANGED,
                detail: Some(name.to_owned()),
            }));
        }
        ColumnInference::Holding(inferred) => (inferred.get(name), false),
        ColumnInference::Settled(inferred) => (inferred.get(name), true),
    };
    if inferred.is_none() {
        expansion.block_memo();
    }
    Ok(match (declared, inferred) {
        (declared, None) if !settled => {
            catalog
                .pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_or_insert_with(|| name.to_owned());
            declared.and_then(|_| {
                Err(refusal(
                    format!("model '{name}' has no inferred columns yet"),
                    if open {
                        ENFORCED_COLUMNS_HELP
                    } else {
                        "declare the model's columns in its MODEL header"
                    },
                ))
            })
        }
        (Ok(_), None) if open => Err(open_refusal(name, None)),
        (Ok(_), Some(Err(reason))) if open => Err(open_refusal(name, Some(reason))),
        (Ok(columns), Some(Ok(inferred))) if open => Ok(overlaid(&columns, inferred)),
        (Ok(columns), Some(Ok(inferred))) => Ok(typed_from(columns, inferred)),
        (Err(refused), Some(Ok(inferred))) if refused.inferable => Ok(inferred.clone()),
        (Err(refused), Some(Err(reason))) if refused.inferable => Err(refusal(
            format!(
                "model '{name}' declares no columns, and its columns cannot be inferred: {reason}"
            ),
            ENFORCED_COLUMNS_HELP,
        )),
        (declared, _) => declared,
    })
}

/// Why a model that declares columns without `contract enforced` has no columns to return.
fn open_refusal(name: &str, reason: Option<&String>) -> ColumnsRefusal {
    refusal(
        match reason {
            Some(reason) => format!(
                "model '{name}' declares columns without `contract enforced`, so ctx.columns \
                 returns its inferred columns, and they cannot be inferred: {reason}"
            ),
            None => format!(
                "model '{name}' declares columns without `contract enforced`, so ctx.columns \
                 returns its inferred columns, and they are not available here"
            ),
        },
        ENFORCED_COLUMNS_HELP,
    )
}

/// `inferred` in select order, each column taking the declared type of the same name when it has one.
fn overlaid(declared: &[DeclaredColumn], inferred: &[DeclaredColumn]) -> Vec<DeclaredColumn> {
    let types: HashMap<String, &String> = declared.iter().filter_map(typed_column).collect();
    inferred
        .iter()
        .map(|(column, column_type)| {
            let overlaid_type: Option<String> = match types.get(&column.to_lowercase()) {
                Some(declared_type) => Some((*declared_type).clone()),
                None => column_type.clone(),
            };
            (column.clone(), overlaid_type)
        })
        .collect()
}

/// A declared column's lowercased name and its type, when it declares one.
fn typed_column((column, column_type): &DeclaredColumn) -> Option<(String, &String)> {
    Some((column.to_lowercase(), column_type.as_ref()?))
}

/// `declared` with each untyped column taking the type `inferred` gives the same name.
fn typed_from(declared: Vec<DeclaredColumn>, inferred: &[DeclaredColumn]) -> Vec<DeclaredColumn> {
    let types: HashMap<String, &Option<String>> = inferred
        .iter()
        .map(|(column, column_type)| (column.to_lowercase(), column_type))
        .collect();
    declared
        .into_iter()
        .map(|(column, column_type)| {
            let column_type: Option<String> = column_type.or_else(|| {
                types
                    .get(&column.to_lowercase())
                    .and_then(|found| (*found).clone())
            });
            (column, column_type)
        })
        .collect()
}

/// The model's declared columns: its public model schema's, then the MODEL header's.
fn declared_model_columns(
    catalog: &DeclaredColumnCatalog,
    py: Python<'_>,
    name: &str,
) -> PyResult<Result<Vec<DeclaredColumn>, ColumnsRefusal>> {
    let models = catalog
        .models
        .get_or_try_init(|| model_index(catalog.discovered.bind(py).as_any()))?;
    let Some(header) = models.get(name) else {
        return Ok(Err(unknown("model", name)));
    };
    let Some(header) = header.clone() else {
        return Ok(Err(refusal(
            format!("model '{name}' declares its columns in a form it cannot read"),
            "declare the model's columns as a literal `columns (...)` list in its MODEL header",
        )));
    };
    let mut columns: Vec<DeclaredColumn> = Vec::new();
    if let Some(schema) = &header.model_schema {
        let schemas = catalog
            .schemas
            .get_or_try_init(|| schema_index(catalog.discovered.bind(py).as_any()))?;
        let Some(schema_columns) = schemas.get(schema) else {
            return Ok(Err(refusal(
                format!(
                    "model '{name}' takes its columns from model schema '{schema}', which is not a \
                     public model schema"
                ),
                "make the schema public, or declare the model's columns in its MODEL header",
            )));
        };
        columns.extend(schema_columns.iter().cloned());
    }
    let mut positions: HashMap<String, usize> = HashMap::new();
    for (position, (named, _)) in columns.iter().enumerate() {
        positions.entry(named.to_lowercase()).or_insert(position);
    }
    for (column, column_type) in header.columns {
        match positions.get(&column.to_lowercase()) {
            Some(&position) => {
                let named_type: &mut Option<String> = &mut columns[position].1;
                if named_type.is_none() {
                    *named_type = column_type;
                }
            }
            None => {
                positions.insert(column.to_lowercase(), columns.len());
                columns.push((column, column_type));
            }
        }
    }
    Ok(if columns.is_empty() {
        Err(undeclared("model", name, name))
    } else {
        Ok(columns)
    })
}

/// Each discovered source's declared columns by name; the first file to declare a name wins.
fn source_index(discovered: &Bound<'_, PyAny>) -> PyResult<HashMap<String, Vec<DeclaredColumn>>> {
    let mut index: HashMap<String, Vec<DeclaredColumn>> = HashMap::new();
    for file in native_field(discovered, "source_files")?.try_iter()? {
        for entry in native_field(&file?, "source_entries")?.try_iter()? {
            let entry = entry?;
            let name: String = native_field(&entry, "name")?.extract()?;
            if index.contains_key(&name) {
                continue;
            }
            let mut columns: Vec<DeclaredColumn> = Vec::new();
            for column in native_field(&entry, "columns")?.try_iter()? {
                let column = column?;
                columns.push((
                    native_field(&column, "name")?.extract()?,
                    native_field(&column, "type")?.extract()?,
                ));
            }
            index.insert(name, columns);
        }
    }
    Ok(index)
}

/// Each discovered SQL model's header columns by model name; `None` where only Python parses them.
fn model_index(
    discovered: &Bound<'_, PyAny>,
) -> PyResult<HashMap<String, Option<HeaderColumnTypes>>> {
    let mut index: HashMap<String, Option<HeaderColumnTypes>> = HashMap::new();
    for file in native_field(discovered, "model_files")?.try_iter()? {
        let file: Bound<'_, NativeModelFile> = file?.cast_into()?;
        let file: &NativeModelFile = file.get();
        let (Some(texts), values) = (file.paths.texts.as_ref(), file.native_header_values()) else {
            continue;
        };
        index.entry(texts.name.clone()).or_insert_with(|| {
            values.and_then(|values| header_column_types(values, &texts.posix_path))
        });
    }
    Ok(index)
}

/// The names of the discovered models whose layered config sets `contract enforced`.
fn enforced_index(
    discovered: &Bound<'_, PyAny>,
    macro_context: &Bound<'_, PyAny>,
) -> PyResult<HashSet<String>> {
    let paths: HashSet<String> = enforced_contract_models(
        discovered,
        (
            &native_field(macro_context, "vars")?,
            &native_field(macro_context, "target_name")?,
        ),
    )?;
    let mut names: HashSet<String> = HashSet::new();
    for file in native_field(discovered, "model_files")?.try_iter()? {
        let file: Bound<'_, NativeModelFile> = file?.cast_into()?;
        if let Some(texts) = file.get().paths.texts.as_ref()
            && paths.contains(&texts.relative_path)
        {
            names.insert(texts.name.clone());
        }
    }
    Ok(names)
}

/// Each public model schema's columns by schema name, inherited columns first.
fn schema_index(discovered: &Bound<'_, PyAny>) -> PyResult<HashMap<String, Vec<DeclaredColumn>>> {
    let mut index: HashMap<String, Vec<DeclaredColumn>> = HashMap::new();
    for (name, declaration) in public_model_schema_index(discovered.clone())?.iter() {
        let mut columns: Vec<DeclaredColumn> = Vec::new();
        for column in native_field(&declaration, "columns")?.try_iter()? {
            let column = column?;
            columns.push((
                native_field(&column, "name")?.extract()?,
                native_field(&column, "type")?.extract()?,
            ));
        }
        index.insert(name.extract()?, columns);
    }
    Ok(index)
}

fn refusal(message: String, help: &str) -> ColumnsRefusal {
    ColumnsRefusal {
        message,
        help: help.to_owned(),
        unknown: false,
        inferable: false,
    }
}

fn unknown(kind: &str, name: &str) -> ColumnsRefusal {
    ColumnsRefusal {
        message: format!("unknown {kind} '{name}'"),
        help: format!("pass the name of a {kind} the project declares"),
        unknown: true,
        inferable: false,
    }
}

fn undeclared(kind: &str, name: &str, selector: &str) -> ColumnsRefusal {
    ColumnsRefusal {
        inferable: kind == MODEL_READ_KIND,
        ..refusal(
            format!("{kind} '{name}' declares no columns"),
            &format!(
                "run `sqb contract generate --from <target> --select {selector} --write` to add them"
            ),
        )
    }
}

/// A catalog over `discovered`, the project's discovered inputs.
pub(crate) fn catalog(discovered: Py<NativeRecord>) -> DeclaredColumnCatalog {
    DeclaredColumnCatalog {
        discovered,
        sources: OnceCell::new(),
        models: OnceCell::new(),
        schemas: OnceCell::new(),
        enforced: OnceCell::new(),
        inference: std::sync::Mutex::new(ColumnInference::Off),
        pending: std::sync::Mutex::new(None),
    }
}

/// The `(name, type)` pairs as a tuple of 2-tuples.
fn column_tuple<'py>(py: Python<'py>, columns: &[DeclaredColumn]) -> PyResult<Bound<'py, PyTuple>> {
    PyTuple::new(
        py,
        columns
            .iter()
            .map(|(name, kind)| (name.as_str(), kind.as_deref())),
    )
}
