//! The checks `check_loader` runs on a `@loader`'s options before and after SQLLoad reads them.

use sqlload::adapters::contract::types::SqlAdapter;
use sqlload::adapters::dispatch::main::dialect::sql_adapter::sql_adapter;
use sqlload::column_types::models::Warehouse;
use sqlload::load_naming::main::loaded_name::loaded_name;
use sqlload::load_naming::models::Naming;
use sqlload::python_sources::models::PythonSource;

use crate::loads::_helpers::settings::{column_types, refuse_warehouse_name};
use crate::loads::constants::{
    COLUMNS, CONNECTION, LOADER_OWNED_KEYS, NAMING, ON_SCHEMA_CHANGE, RENAMED_STRATEGY,
    REPLACE_STRATEGY, SNAKE_CASE_NAMING, SOURCE_NAMING, TABLE_NAME, TABLES, WRITE_STRATEGY,
};
use crate::loads::models::{LoadCheck, LoadProblem, LoaderDeclaration};

/// An option SQLBuild decides itself, or SQLBuild's old name for the replace strategy.
pub(crate) fn refused_option(loader: &LoaderDeclaration) -> Result<(), LoadProblem> {
    for (key, instead) in LOADER_OWNED_KEYS {
        if loader.settings.contains_key(key) {
            return Err(LoadProblem {
                message: format!("@loader can't set {key}; {instead}"),
                path: vec![key.to_owned()],
            });
        }
    }
    if loader.fills_source && loader.settings.contains_key(ON_SCHEMA_CHANGE) {
        return Err(LoadProblem {
            message: format!(
                "@loader can't set {ON_SCHEMA_CHANGE}; set it on the source it fills, in its \
                 sources file"
            ),
            path: vec![ON_SCHEMA_CHANGE.to_owned()],
        });
    }
    if loader
        .settings
        .get(WRITE_STRATEGY)
        .and_then(toml::Value::as_str)
        == Some(RENAMED_STRATEGY)
    {
        return Err(LoadProblem {
            message: format!(
                "write_strategy \"{RENAMED_STRATEGY}\" is now \"{REPLACE_STRATEGY}\", as SQLLoad names it"
            ),
            path: vec![WRITE_STRATEGY.to_owned()],
        });
    }
    Ok(())
}

/// A connection the loader names that is a target's warehouse, not a source connection.
pub(crate) fn refused_connection(
    check: &LoadCheck,
    loader: &LoaderDeclaration,
) -> Result<(), LoadProblem> {
    refuse_warehouse_name(check, loader.connection.as_deref())
}

/// Refuse a table name that snake_case loads as another relation, compared as the warehouse folds unquoted names; an intermediate loader without `naming` loads under `naming = "source"`, which lowers a name SQLBuild gives it.
pub(crate) fn renamed_table(
    check: &LoadCheck,
    loader: &LoaderDeclaration,
) -> Result<(), LoadProblem> {
    let self_managed: bool = loader.fills_source && !loader.settings.contains_key(WRITE_STRATEGY);
    let snake_case: bool = match loader.settings.get(NAMING).and_then(toml::Value::as_str) {
        Some(naming) => naming == SNAKE_CASE_NAMING,
        None => loader.fills_source,
    };
    if self_managed || !snake_case {
        return Ok(());
    }
    let adapter: &dyn SqlAdapter = sql_adapter(check.warehouse);
    let loaded: String = loaded_name(
        Naming::SnakeCase,
        &loader.table,
        adapter.max_identifier_length(),
    );
    let same = |name: &str| match check.warehouse {
        Warehouse::BigQuery | Warehouse::ClickHouse | Warehouse::Parquet => name == loader.table,
        _ => name.eq_ignore_ascii_case(&loader.table),
    };
    if same(&loaded) {
        return Ok(());
    }
    let rename: String = match loader.fills_source {
        true => format!("set `table: {loaded}` in its sources file"),
        false => format!("name the table {loaded} in destination="),
    };
    let source_naming: String = match same(&loader.table.to_ascii_lowercase()) {
        true => format!(", or set naming=\"{SOURCE_NAMING}\" on the @loader"),
        false => String::new(),
    };
    let owner: String = match loader.fills_source {
        true => format!("source '{}' names its table", loader.name),
        false => "its destination names the table".to_owned(),
    };
    Err(LoadProblem {
        message: format!(
            "{owner} {}, which the @loader's snake_case naming loads as {loaded}, another table in \
             {}; {rename}{source_naming}",
            loader.table, check.warehouse
        ),
        path: Vec::new(),
    })
}

/// The loader's options with the declared column types of the source it fills, as SQLLoad reads them in `warehouse`.
pub(crate) fn table_settings(loader: &LoaderDeclaration, warehouse: Warehouse) -> toml::Table {
    let mut table: toml::Table = loader.settings.clone();
    if !loader.columns.is_empty() {
        table.insert(
            COLUMNS.to_owned(),
            toml::Value::Table(column_types(&loader.columns, warehouse)),
        );
    }
    if let Some(policy) = &loader.on_schema_change {
        table.insert(
            ON_SCHEMA_CHANGE.to_owned(),
            toml::Value::String(policy.clone()),
        );
    }
    table
}

/// `loader` as the one-table Python source SQLLoad declares for an `@sl.table`.
pub(crate) fn python_source(
    loader: &LoaderDeclaration,
    table: &toml::Table,
) -> Result<PythonSource, LoadProblem> {
    let mut settings = serde_json::Map::new();
    if let Some(connection) = &loader.connection {
        settings.insert(CONNECTION.to_owned(), connection.clone().into());
    }
    settings.insert(TABLE_NAME.to_owned(), loader.table.clone().into());
    let mut tables = serde_json::Map::new();
    tables.insert(
        loader.name.clone(),
        serde_json::to_value(table).map_err(|error| LoadProblem {
            message: error.to_string(),
            path: Vec::new(),
        })?,
    );
    settings.insert(TABLES.to_owned(), serde_json::Value::Object(tables));
    Ok(PythonSource::new(
        loader.name.clone(),
        loader.module.clone(),
        settings,
    ))
}

/// SQLLoad's message about the Python source it knows `loader` as, named as the `@loader`.
pub(crate) fn loader_problem(loader: &LoaderDeclaration, message: &str) -> LoadProblem {
    let mut text: String = message.trim_end().to_owned();
    for kind in ["table", "source"] {
        let place: String = format!("Python {kind} {} ({})", loader.name, loader.module);
        text = text
            .replace(&format!("{place}: "), "")
            .replace(&format!(" in {place}"), "")
            .replace(&place, &format!("@loader '{}'", loader.name));
    }
    LoadProblem {
        message: text,
        path: Vec::new(),
    }
}
