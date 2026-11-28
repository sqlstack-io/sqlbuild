//! The destination names of a load's tables, where compile can know them: literal `include` entries, and the tables `load.tables` names.

use sqlload::load_naming::main::loaded_name::loaded_name;
use sqlload::load_naming::models::Naming;

use crate::loads::constants::{
    GLOB_CHARACTERS, INCLUDE, LOAD_NAME_SEPARATOR, NAME, NAMING, TABLE_NAME, TABLES, TEMPLATE_OPEN,
};
use crate::loads::models::{KnownTable, KnownTables};

/// The tables of the load `load` that compile can name, as SQLLoad names them; a pattern or a name template leaves the rest to the plan.
pub(crate) fn known_tables(load: &str, settings: &toml::Table) -> KnownTables {
    let naming: Naming = match settings.get(NAMING).and_then(toml::Value::as_str) {
        Some("source") => Naming::Source,
        Some("snake_case") | None => Naming::SnakeCase,
        Some(_) => {
            return KnownTables {
                tables: Vec::new(),
                complete: false,
                prefix: None,
            };
        }
    };
    let templated: bool = settings.contains_key(TABLE_NAME);
    let mut tables: Vec<KnownTable> = renamed_tables(load, settings, naming);
    let included: Option<&Vec<toml::Value>> = settings.get(INCLUDE).and_then(toml::Value::as_array);
    let mut complete: bool = !templated && included.is_some();
    for entry in included.into_iter().flatten() {
        let Some(key) = entry.as_str().filter(|key| !key.contains(GLOB_CHARACTERS)) else {
            complete = false;
            continue;
        };
        if templated || tables.iter().any(|table| table.key == key) {
            continue;
        }
        let table: &str = key.rsplit_once('.').map_or(key, |(_, table)| table);
        tables.push(KnownTable {
            key: key.to_owned(),
            destination: filled_name(naming, &format!("{load}{LOAD_NAME_SEPARATOR}{table}")),
            renamed: false,
        });
    }
    KnownTables {
        tables,
        complete,
        prefix: (!templated).then(|| format!("{load}{LOAD_NAME_SEPARATOR}")),
    }
}

/// Each `load.tables` entry that sets `name`, with the destination SQLLoad gives it: the name itself, or its template filled in.
fn renamed_tables(load: &str, settings: &toml::Table, naming: Naming) -> Vec<KnownTable> {
    let Some(tables) = settings.get(TABLES).and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    tables
        .iter()
        .filter_map(|(key, table)| {
            let name: &str = table.get(NAME)?.as_str()?;
            let destination: String = match name.contains(TEMPLATE_OPEN) {
                false => loaded_name(naming, name, None),
                true => filled_name(naming, &filled_template(name, load, key)),
            };
            Some(KnownTable {
                key: key.clone(),
                destination,
                renamed: true,
            })
        })
        .collect()
}

/// `template` with `{source}`, `{schema}` and `{table}` filled in for the table `key` of the load `load`.
fn filled_template(template: &str, load: &str, key: &str) -> String {
    let (schema, table) = key.rsplit_once('.').unwrap_or(("", key));
    template
        .replace("{source}", load)
        .replace("{schema}", schema)
        .replace("{table}", table)
}

/// A filled-in template name as it loads under `naming`: in lower case under `naming = "source"`.
fn filled_name(naming: Naming, filled: &str) -> String {
    let filled: String = match naming {
        Naming::Source => filled.to_ascii_lowercase(),
        Naming::SnakeCase => filled.to_owned(),
    };
    loaded_name(naming, &filled, None)
}
