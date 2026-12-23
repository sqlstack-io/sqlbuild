//! A sources file's `load:` and the source entries it fills.

use sqlbuild_model_config::errors::ConfigError;
use sqlbuild_model_config::types::{AuthoredNode, NodeKind};

use crate::constants::LOAD_DEPENDS_ON_KEY;
use crate::yaml_entries::_helpers::fields::{Site, get, required_text};
use crate::yaml_entries::_helpers::sources::source_entry;
use crate::yaml_entries::constants::{
    FILES_LOAD_KIND, LOAD_DEPENDENCY_KINDS, LOAD_FILES_TABLE_NAME_KEY, LOAD_KEY, LOAD_KIND_KEY,
    LOAD_NAME_SEPARATOR, LOAD_OWNED_KEYS, LOAD_TABLE_NAME_KEY, LOAD_TABLES_KEY, LOCATION_KEYS,
    TABLE_KEY, TEMPLATE_OPEN,
};
use crate::yaml_entries::models::{ParsedLoad, ParsedSourceEntry};

/// The file's `load:`, its `name` checked; SQLLoad reads the rest.
pub(crate) fn sources_load<N: AuthoredNode>(
    payload: &[(N, N)],
    path: &str,
) -> Result<Option<ParsedLoad<N>>, ConfigError> {
    let Some(block) = get(payload, LOAD_KEY) else {
        return Ok(None);
    };
    if block.kind() != NodeKind::Map {
        return Err(ConfigError::compile(format!(
            "{path} load must be a mapping of SQLLoad source settings with a name"
        )));
    }
    let site = Site {
        path,
        label: "load",
    };
    let name: String = required_text(&block.entries(), "name", site)?
        .text()
        .unwrap_or_default();
    let depends_on: Vec<String> = load_dependencies(block, (&name, path))?;
    Ok(Some(ParsedLoad {
        name,
        block: block.clone(),
        depends_on,
    }))
}

/// The load's `depends_on` entries, refusing one that isn't a `kind:name` text of a kind a load can follow.
fn load_dependencies<N: AuthoredNode>(
    block: &N,
    (load, path): (&str, &str),
) -> Result<Vec<String>, ConfigError> {
    let Some(declared) = get(&block.entries(), LOAD_DEPENDS_ON_KEY).cloned() else {
        return Ok(Vec::new());
    };
    let kinds: String = LOAD_DEPENDENCY_KINDS.join(", ");
    if declared.kind() != NodeKind::List {
        return Err(ConfigError::compile(format!(
            "{path} load '{load}': {LOAD_DEPENDS_ON_KEY} must be a list of `kind:name` \
             entries, such as `asset:export_orders`; kinds are {kinds}"
        )));
    }
    declared
        .items()
        .iter()
        .map(|item| dependency(item, (load, path), &kinds))
        .collect()
}

/// One `depends_on` entry's text, refusing one that isn't `kind:name` of a kind a load can follow.
fn dependency<N: AuthoredNode>(
    item: &N,
    (load, path): (&str, &str),
    kinds: &str,
) -> Result<String, ConfigError> {
    match item.text() {
        Some(entry) if is_dependency(&entry) => Ok(entry),
        _ => Err(ConfigError::compile(format!(
            "{path} load '{load}': {LOAD_DEPENDS_ON_KEY} entry {} isn't `kind:name`; \
             kinds are {kinds}",
            item.python_repr()
        ))),
    }
}

/// Whether `entry` is `kind:name` with a kind a load can follow and a non-blank name.
fn is_dependency(entry: &str) -> bool {
    entry.split_once(':').is_some_and(|(kind, name)| {
        LOAD_DEPENDENCY_KINDS.contains(&kind) && !name.trim().is_empty()
    })
}

/// The load that fills the source `name`, refusing the keys the load decides: its table (`table:`, else its name) is `{load}__{table}`, a `load.tables` entry's `name` or a files load's literal `table_name`, or `table:` alone points it at the load.
fn filling_load<N: AuthoredNode>(
    entry: &[(N, N)],
    (name, load): (&str, Option<&ParsedLoad<N>>),
    path: &str,
) -> Result<Option<String>, ConfigError> {
    let Some(load) = load else {
        return Ok(None);
    };
    let table: Option<String> = get(entry, TABLE_KEY).and_then(AuthoredNode::text);
    let physical: &str = table.as_deref().unwrap_or(name);
    let named: bool = physical
        .strip_prefix(load.name.as_str())
        .and_then(|rest| rest.strip_prefix(LOAD_NAME_SEPARATOR))
        .is_some_and(|table| !table.is_empty());
    let renamed: bool = renamed_tables(&load.block)
        .iter()
        .any(|renamed| renamed.eq_ignore_ascii_case(physical));
    let pointed: bool =
        table.is_some() && LOCATION_KEYS.iter().all(|key| get(entry, key).is_none());
    if !(named || renamed || pointed) {
        return Ok(None);
    }
    for (key, instead) in LOAD_OWNED_KEYS {
        if get(entry, key).is_some() {
            return Err(ConfigError::compile(format!(
                "{path} source '{name}' is filled by the load '{}', so it can't set {key}; \
                 {instead}",
                load.name
            )));
        }
    }
    Ok(Some(load.name.clone()))
}

/// The literal destination names the load gives its tables: a files load's `table_name`, and each `load.tables` entry's `name`.
fn renamed_tables<N: AuthoredNode>(block: &N) -> Vec<String> {
    let entries = block.entries();
    let tables: Vec<(N, N)> = get(&entries, LOAD_TABLES_KEY)
        .filter(|tables| tables.kind() == NodeKind::Map)
        .map(AuthoredNode::entries)
        .unwrap_or_default();
    tables
        .iter()
        .filter(|(_, table)| table.kind() == NodeKind::Map)
        .filter_map(|(_, table)| {
            get(&table.entries(), LOAD_TABLE_NAME_KEY).and_then(AuthoredNode::text)
        })
        .chain(
            get(&entries, LOAD_FILES_TABLE_NAME_KEY)
                .filter(|_| {
                    get(&entries, LOAD_KIND_KEY)
                        .and_then(AuthoredNode::text)
                        .as_deref()
                        == Some(FILES_LOAD_KIND)
                })
                .and_then(AuthoredNode::text),
        )
        .filter(|renamed| !renamed.contains(TEMPLATE_OPEN))
        .collect()
}

/// Refuse an `on_schema_change` on the source `name` when no load or `@loader` fills it.
fn refuse_unfilled_schema_policy<N: AuthoredNode>(
    source: &ParsedSourceEntry<N>,
    (name, load): (&str, Option<&str>),
    path: &str,
) -> Result<(), ConfigError> {
    if load.is_some() || source.managed || source.on_schema_change.is_none() {
        return Ok(());
    }
    Err(ConfigError::compile(format!(
        "{path} source '{name}' can't set on_schema_change; it says how the load or @loader \
         that fills a source meets new and missing columns, and nothing fills this one"
    )))
}

/// One `sources:` entry, linked to the file's load when it fills it, which then names its schema.
pub(crate) fn document_source<N: AuthoredNode>(
    entries: &[(N, N)],
    (load, destination_schema): (Option<&ParsedLoad<N>>, Option<&N>),
    path: &str,
) -> Result<ParsedSourceEntry<N>, ConfigError> {
    let name: String = get(entries, "name")
        .and_then(AuthoredNode::text)
        .unwrap_or_default();
    let load: Option<String> = filling_load(entries, (&name, load), path)?;
    let mut source: ParsedSourceEntry<N> = source_entry(entries, path)?;
    if load.is_some() {
        source.schema = destination_schema.cloned();
    }
    refuse_unfilled_schema_policy(&source, (&name, load.as_deref()), path)?;
    source.load = load;
    Ok(source)
}
