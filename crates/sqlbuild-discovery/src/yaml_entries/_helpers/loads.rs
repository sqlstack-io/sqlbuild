//! A sources file's loads, from its `load:` or its `loads:` and their `load_defaults`, and the source entries they fill.

use sqlbuild_model_config::errors::ConfigError;
use sqlbuild_model_config::types::{AuthoredNode, NodeKind};

use crate::constants::LOAD_DEPENDS_ON_KEY;
use crate::yaml_entries::_helpers::fields::{Site, get, required_text};
use crate::yaml_entries::_helpers::sources::source_entry;
use crate::yaml_entries::constants::{
    DESTINATION_SCHEMA_KEY, FILES_LOAD_KIND, LOAD_DEFAULTS_KEY, LOAD_DEPENDENCY_KINDS,
    LOAD_FILES_TABLE_NAME_KEY, LOAD_KEY, LOAD_KIND_KEY, LOAD_NAME_SEPARATOR, LOAD_OWNED_KEYS,
    LOAD_TABLE_NAME_KEY, LOAD_TABLES_KEY, LOAD_UNSHARED_KEYS, LOADS_KEY, LOCATION_KEYS, TABLE_KEY,
    TEMPLATE_OPEN,
};
use crate::yaml_entries::models::{ParsedLoad, ParsedSourceEntry};

/// The file's loads, each `name` checked and the `load_defaults` it doesn't set added; SQLLoad reads the rest.
pub(crate) fn sources_loads<N: AuthoredNode>(
    payload: &[(N, N)],
    path: &str,
) -> Result<Vec<ParsedLoad<N>>, ConfigError> {
    let defaults: Option<&N> = get(payload, LOAD_DEFAULTS_KEY);
    match (get(payload, LOAD_KEY), get(payload, LOADS_KEY)) {
        (Some(_), Some(_)) => Err(ConfigError::compile(format!(
            "{path} declares both load and loads; list every load of the file under loads"
        ))),
        (Some(_), None) if defaults.is_some() => Err(ConfigError::compile(format!(
            "{path} load_defaults applies to the entries of loads; list the file's loads under \
             loads, or set the settings in load"
        ))),
        (Some(block), None) => {
            let site = Site {
                path,
                label: "load",
            };
            Ok(vec![parsed_load(block, (&[], None), site)?])
        }
        (None, Some(list)) => listed_loads(list, defaults, path),
        (None, None) if defaults.is_some() => Err(ConfigError::compile(format!(
            "{path} load_defaults applies to the entries of loads, and the file has none"
        ))),
        (None, None) => Ok(Vec::new()),
    }
}

/// The loads of a `loads:` list, each with the `load_defaults` it doesn't set.
fn listed_loads<N: AuthoredNode>(
    list: &N,
    defaults: Option<&N>,
    path: &str,
) -> Result<Vec<ParsedLoad<N>>, ConfigError> {
    if list.kind() != NodeKind::List {
        return Err(ConfigError::compile(format!(
            "{path} loads must be a list of loads, each a mapping of SQLLoad source settings \
             with a name"
        )));
    }
    let defaults: Vec<(N, N)> = shared_defaults(defaults, path)?;
    let mut loads: Vec<ParsedLoad<N>> = Vec::new();
    for (position, block) in list.items().iter().enumerate() {
        let label: String = format!("loads entry {}", position + 1);
        let site = Site {
            path,
            label: &label,
        };
        loads.push(parsed_load(block, (&defaults, Some(position)), site)?);
    }
    Ok(loads)
}

/// The `load_defaults` entries, refusing a key each load must set for itself.
fn shared_defaults<N: AuthoredNode>(
    defaults: Option<&N>,
    path: &str,
) -> Result<Vec<(N, N)>, ConfigError> {
    let Some(defaults) = defaults else {
        return Ok(Vec::new());
    };
    if defaults.kind() != NodeKind::Map {
        return Err(ConfigError::compile(format!(
            "{path} load_defaults must be a mapping of the SQLLoad source settings the file's \
             loads share"
        )));
    }
    let entries: Vec<(N, N)> = defaults.entries();
    if let Some(key) = LOAD_UNSHARED_KEYS
        .iter()
        .find(|key| get(&entries, key).is_some())
    {
        return Err(ConfigError::compile(format!(
            "{path} load_defaults can't set {key}; each load sets its own"
        )));
    }
    Ok(entries)
}

/// One load's mapping as a `ParsedLoad`: its own settings, then each default it doesn't set, a null of its own dropping the default.
fn parsed_load<N: AuthoredNode>(
    block: &N,
    (defaults, position): (&[(N, N)], Option<usize>),
    site: Site<'_>,
) -> Result<ParsedLoad<N>, ConfigError> {
    if block.kind() != NodeKind::Map {
        return Err(site.error("must be a mapping of SQLLoad source settings with a name"));
    }
    let own: Vec<(N, N)> = block.entries();
    let name: String = required_text(&own, "name", site)?
        .text()
        .unwrap_or_default();
    let sets = |entries: &[(N, N)], key: &N| -> bool {
        key.text()
            .is_some_and(|key| entries.iter().any(|(name, _)| name.is_text(&key)))
    };
    let mut settings: Vec<(N, N)> = own
        .iter()
        .filter(|(key, value)| value.kind() != NodeKind::Null || !sets(defaults, key))
        .cloned()
        .collect();
    settings.extend(defaults.iter().filter(|(key, _)| !sets(&own, key)).cloned());
    let depends_on: Vec<String> = load_dependencies(&settings, (&name, site.path))?;
    Ok(ParsedLoad {
        name,
        settings,
        position,
        depends_on,
    })
}

/// The schema `load`'s tables land in when it names its own.
pub(crate) fn destination_schema<N: AuthoredNode>(load: &ParsedLoad<N>) -> Option<N> {
    get(&load.settings, DESTINATION_SCHEMA_KEY).cloned()
}

/// The load's `depends_on` entries, refusing one that isn't a `kind:name` text of a kind a load can follow.
fn load_dependencies<N: AuthoredNode>(
    settings: &[(N, N)],
    (load, path): (&str, &str),
) -> Result<Vec<String>, ConfigError> {
    let Some(declared) = get(settings, LOAD_DEPENDS_ON_KEY).cloned() else {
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

/// Whether `load` names the table `physical` `{load}__{table}`.
fn prefixes<N: AuthoredNode>(load: &ParsedLoad<N>, physical: &str) -> bool {
    physical
        .strip_prefix(load.name.as_str())
        .and_then(|rest| rest.strip_prefix(LOAD_NAME_SEPARATOR))
        .is_some_and(|table| !table.is_empty())
}

/// Whether `load` gives the table `physical` as a `load.tables` entry's `name` or a files load's literal `table_name`, as SQLLoad's case-folded names compare.
fn renames<N: AuthoredNode>(load: &ParsedLoad<N>, physical: &str) -> bool {
    renamed_tables(&load.settings)
        .iter()
        .any(|renamed| renamed.eq_ignore_ascii_case(physical))
}

/// The loads of `loads` naming the table `physical`: each giving it as a `load.tables` entry's `name` or a files load's literal `table_name`, else the longest one whose name and `__` begin it.
fn naming<'a, N: AuthoredNode>(
    loads: &'a [ParsedLoad<N>],
    physical: &str,
) -> Vec<&'a ParsedLoad<N>> {
    let renaming: Vec<&ParsedLoad<N>> = loads
        .iter()
        .filter(|load| renames(load, physical))
        .collect();
    if !renaming.is_empty() {
        return renaming;
    }
    loads
        .iter()
        .filter(|load| prefixes(load, physical))
        .max_by_key(|load| load.name.len())
        .into_iter()
        .collect()
}

/// The load of `loads` that fills the source `name`, which reads its `table:`, else its name: the load naming that table, or a `load:` alone when `table:` and no location key point the source at it. In a `loads:` file each source needs exactly one.
fn filling_load<'a, N: AuthoredNode>(
    entry: &[(N, N)],
    (name, loads): (&str, &'a [ParsedLoad<N>]),
    path: &str,
) -> Result<Option<&'a ParsedLoad<N>>, ConfigError> {
    let table: Option<String> = get(entry, TABLE_KEY).and_then(AuthoredNode::text);
    let physical: &str = table.as_deref().unwrap_or(name);
    let pointed: bool =
        table.is_some() && LOCATION_KEYS.iter().all(|key| get(entry, key).is_none());
    let filling: Vec<&ParsedLoad<N>> = naming(loads, physical);
    match (filling.as_slice(), loads) {
        ([load], _) => Ok(Some(*load)),
        ([], [single]) if single.position.is_none() => Ok(pointed.then_some(single)),
        ([], []) => Ok(None),
        ([], _) if pointed => Err(ConfigError::compile(format!(
            "{path} source '{name}' reads the table '{physical}', which no load in the file \
             names; name the table {{load}}__{physical} after the load that fills it, or name \
             it under that load's tables"
        ))),
        ([], _) => Err(ConfigError::compile(format!(
            "{path} source '{name}' is filled by no load in the file; name it {{load}}__{name} \
             after the load that fills it or name it under that load's tables, or move an \
             external source to a sources file without loads"
        ))),
        (several, _) => {
            let names: Vec<String> = several
                .iter()
                .map(|load| format!("'{}'", load.name))
                .collect();
            Err(ConfigError::compile(format!(
                "{path} source '{name}' reads a table the loads {} each name; give each load's \
                 table its own name",
                names.join(" and ")
            )))
        }
    }
}

/// Refuse a key the load decides on a source it fills.
fn refuse_owned_keys<N: AuthoredNode>(
    entry: &[(N, N)],
    (name, load): (&str, &str),
    path: &str,
) -> Result<(), ConfigError> {
    match LOAD_OWNED_KEYS
        .iter()
        .find(|(key, _)| get(entry, key).is_some())
    {
        Some((key, instead)) => Err(ConfigError::compile(format!(
            "{path} source '{name}' is filled by the load '{load}', so it can't set {key}; \
             {instead}"
        ))),
        None => Ok(()),
    }
}

/// The literal destination names the load gives its tables: a files load's `table_name`, and each `load.tables` entry's `name`.
fn renamed_tables<N: AuthoredNode>(entries: &[(N, N)]) -> Vec<String> {
    let tables: Vec<(N, N)> = get(entries, LOAD_TABLES_KEY)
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
            get(entries, LOAD_FILES_TABLE_NAME_KEY)
                .filter(|_| {
                    get(entries, LOAD_KIND_KEY)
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

/// One `sources:` entry, linked to the file's load that fills it, which then names its schema.
pub(crate) fn document_source<N: AuthoredNode>(
    entries: &[(N, N)],
    loads: &[ParsedLoad<N>],
    path: &str,
) -> Result<ParsedSourceEntry<N>, ConfigError> {
    let name: String = get(entries, "name")
        .and_then(AuthoredNode::text)
        .unwrap_or_default();
    let load: Option<&ParsedLoad<N>> = filling_load(entries, (&name, loads), path)?;
    if let Some(load) = load {
        refuse_owned_keys(entries, (&name, &load.name), path)?;
    }
    let mut source: ParsedSourceEntry<N> = source_entry(entries, path)?;
    if let Some(load) = load {
        source.schema = destination_schema(load);
    }
    let load: Option<String> = load.map(|load| load.name.clone());
    refuse_unfilled_schema_policy(&source, (&name, load.as_deref()), path)?;
    source.load = load;
    Ok(source)
}
