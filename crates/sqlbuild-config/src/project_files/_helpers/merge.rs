//! Join one category file's sections into the project document.

use crate::project_files::_helpers::spans::{Lines, line_of};
use crate::project_files::constants::{CATEGORIES, JOINED_RULE_LISTS, RULES_SECTION};
use crate::project_files::models::{CategoryFile, ConfigOrigin};
use crate::project_files::types::{Origins, Section};
use dagnet_discovery::models::ConfigValue;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use std::collections::HashMap;

/// The folder's sections and where each entry came from, as files join them.
pub(crate) struct Joined<'a> {
    pub(crate) sections: Vec<Section>,
    pub(crate) origins: Origins,
    /// Each joined `[rules]` list and the first file that lists it.
    pub(crate) lists: HashMap<String, ConfigOrigin>,
    pub(crate) folder: &'a str,
}

/// One parsed category file and the lines its entries start on.
type Parsed<'p> = (&'p CategoryFile, &'p Lines);

fn text_key(key: &ConfigValue) -> &str {
    match key {
        ConfigValue::String(text) => text,
        _ => "",
    }
}

fn wrong_section(file: &CategoryFile, section: &str, line: usize, folder: &str) -> String {
    let home = CATEGORIES
        .iter()
        .find(|(_, sections)| sections.contains(&section))
        .map_or_else(
            || PROJECT_CONFIG_FILENAME.to_owned(),
            |(category, _)| format!("{folder}/{category}.toml or {folder}/{category}/"),
        );
    format!(
        "{}:{line} holds [{section}], which a {} file cannot hold; move it to {home}",
        file.relative, file.category
    )
}

fn with_section(mut sections: Vec<Section>, section: &str) -> Vec<Section> {
    if !sections.iter().any(|(name, _)| name == section) {
        sections.push((section.to_owned(), Vec::new()));
    }
    sections
}

fn with_entry(
    sections: Vec<Section>,
    section: &str,
    entry: (ConfigValue, ConfigValue),
) -> Vec<Section> {
    let mut sections = with_section(sections, section);
    if let Some((_, entries)) = sections.iter_mut().find(|(name, _)| name == section) {
        entries.push(entry);
    }
    sections
}

fn with_list_items(
    sections: Vec<Section>,
    key: &str,
    items: &[ConfigValue],
) -> (Vec<Section>, usize) {
    let mut sections = with_section(sections, RULES_SECTION);
    let Some((_, entries)) = sections.iter_mut().find(|(name, _)| name == RULES_SECTION) else {
        return (sections, 0);
    };
    let start = match entries.iter_mut().find(|(name, _)| text_key(name) == key) {
        Some((_, ConfigValue::List(existing))) => {
            let start = existing.len();
            existing.extend(items.iter().cloned());
            start
        }
        _ => {
            entries.push((
                ConfigValue::String(key.to_owned()),
                ConfigValue::List(items.to_vec()),
            ));
            0
        }
    };
    (sections, start)
}

fn origin(file: &CategoryFile, lines: &Lines, path: &[&str]) -> ConfigOrigin {
    ConfigOrigin {
        file: file.relative.clone(),
        line: line_of(lines, path),
    }
}

fn mixed_list(key: &str, value_at: &ConfigOrigin, list_at: &ConfigOrigin) -> String {
    format!(
        "{} sets {RULES_SECTION}.{key} to a value that is not a list, and {} lists it; \
         {RULES_SECTION}.{key} is a list of tables in every file",
        value_at.label(),
        list_at.label()
    )
}

fn join_list<'a>(
    joined: Joined<'a>,
    (file, lines): Parsed<'_>,
    key: &str,
    items: &[ConfigValue],
) -> Result<Joined<'a>, String> {
    let here = origin(file, lines, &[RULES_SECTION, key]);
    let entry_key: Vec<String> = vec![RULES_SECTION.to_owned(), key.to_owned()];
    if let Some(value_at) = joined.origins.get(&entry_key) {
        return Err(mixed_list(key, value_at, &here));
    }
    let (sections, start) = with_list_items(joined.sections, key, items);
    let mut origins = joined.origins;
    for index in 0..items.len() {
        let local = index.to_string();
        origins.insert(
            vec![
                RULES_SECTION.to_owned(),
                key.to_owned(),
                (start + index).to_string(),
            ],
            origin(file, lines, &[RULES_SECTION, key, &local]),
        );
    }
    let mut lists = joined.lists;
    lists.entry(key.to_owned()).or_insert(here);
    Ok(Joined {
        sections,
        origins,
        lists,
        folder: joined.folder,
    })
}

fn duplicate(path: &[&str], first: &ConfigOrigin, again: &ConfigOrigin) -> String {
    format!(
        "{} sets {}, which {} already sets; each setting lives in one file",
        again.label(),
        path.join("."),
        first.label()
    )
}

fn join_entry<'a>(
    joined: Joined<'a>,
    parsed: Parsed<'_>,
    section: &str,
    (key, value): (&str, &ConfigValue),
) -> Result<Joined<'a>, String> {
    let joined_list = section == RULES_SECTION && JOINED_RULE_LISTS.contains(&key);
    if let (ConfigValue::List(items), true) = (value, joined_list) {
        return join_list(joined, parsed, key, items);
    }
    let (file, lines) = parsed;
    let here = origin(file, lines, &[section, key]);
    if let Some(list_at) = joined.lists.get(key).filter(|_| joined_list) {
        return Err(mixed_list(key, &here, list_at));
    }
    let entry_key: Vec<String> = vec![section.to_owned(), key.to_owned()];
    if let Some(first) = joined.origins.get(&entry_key) {
        return Err(duplicate(&[section, key], first, &here));
    }
    let sections = with_entry(
        joined.sections,
        section,
        (ConfigValue::String(key.to_owned()), value.clone()),
    );
    let mut origins = joined.origins;
    origins.insert(entry_key, here);
    Ok(Joined {
        sections,
        origins,
        lists: joined.lists,
        folder: joined.folder,
    })
}

/// `joined` with `document`, the parsed `file`, added.
pub(crate) fn join_file<'a>(
    joined: Joined<'a>,
    file: &CategoryFile,
    document: &ConfigValue,
    lines: &Lines,
) -> Result<Joined<'a>, String> {
    let allowed: &[&str] = CATEGORIES
        .iter()
        .find(|(category, _)| *category == file.category)
        .map_or(&[], |(_, sections)| sections);
    let mut joined = joined;
    for (key, value) in document.as_map().unwrap_or_default() {
        let section = text_key(key);
        let line = line_of(lines, &[section]);
        if !allowed.contains(&section) {
            return Err(wrong_section(file, section, line, joined.folder));
        }
        let Some(children) = value.as_map() else {
            return Err(format!(
                "{}:{line} sets {section} to a value; [{section}] must be a table",
                file.relative
            ));
        };
        joined.sections = with_section(joined.sections, section);
        for (child, child_value) in children {
            joined = join_entry(
                joined,
                (file, lines),
                section,
                (text_key(child), child_value),
            )?;
        }
    }
    Ok(joined)
}
