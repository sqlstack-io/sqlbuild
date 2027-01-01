//! The lines that sections, their entries and joined list items start on.

use crate::project_files::constants::{JOINED_RULE_LISTS, RULES_SECTION};
use std::collections::HashMap;
use std::ops::Range;
use toml_edit::{Document, Item, Key, TableLike, Value};

/// Each key path and the one-based line it starts on.
pub(crate) type Lines = HashMap<Vec<String>, usize>;

fn line_at(text: &str, offset: usize) -> usize {
    text.get(..offset).unwrap_or(text).matches('\n').count() + 1
}

fn key_line(text: &str, key: Option<&Key>) -> usize {
    key.and_then(Key::span)
        .map_or(1, |span| line_at(text, span.start))
}

fn item_spans(item: &Item) -> Vec<Option<Range<usize>>> {
    match item {
        Item::ArrayOfTables(tables) => tables.iter().map(|table| table.span()).collect(),
        Item::Value(Value::Array(values)) => values.iter().map(Value::span).collect(),
        _ => Vec::new(),
    }
}

fn joined_items(text: &str, path: &[String], item: &Item) -> Lines {
    item_spans(item)
        .into_iter()
        .enumerate()
        .map(|(index, span)| {
            let line = span.map_or(1, |span| line_at(text, span.start));
            let mut item_path = path.to_vec();
            item_path.push(index.to_string());
            (item_path, line)
        })
        .collect()
}

fn section_entries(text: &str, section: &str, entries: &dyn TableLike) -> Lines {
    let mut lines: Lines = Lines::new();
    for (key, item) in entries.iter() {
        let path = vec![section.to_owned(), key.to_owned()];
        lines.insert(path.clone(), key_line(text, entries.key(key)));
        if section == RULES_SECTION && JOINED_RULE_LISTS.contains(&key) {
            lines.extend(joined_items(text, &path, item));
        }
    }
    lines
}

/// Each top-level section of `text`, each of its entries, and each joined `[rules]` list item, by line.
pub(crate) fn section_lines(text: &str) -> Lines {
    let Ok(document) = Document::parse(text.to_owned()) else {
        return Lines::new();
    };
    let root = document.as_table();
    let mut lines: Lines = Lines::new();
    for (section, item) in root.iter() {
        lines.insert(vec![section.to_owned()], key_line(text, root.key(section)));
        if let Some(entries) = item.as_table_like() {
            lines.extend(section_entries(text, section, entries));
        }
    }
    lines
}

/// The line of the deepest key of `path` that `text` writes, or `None` when it writes none; an index after an array of tables names one of its tables.
pub(crate) fn key_path_line(text: &str, path: &[String]) -> Option<usize> {
    let Ok(document) = Document::parse(text.to_owned()) else {
        return None;
    };
    let line = |span: Option<Range<usize>>| span.map(|span| line_at(text, span.start));
    let mut table: &dyn TableLike = document.as_table();
    let mut found: Option<usize> = None;
    let mut segments = path.iter();
    while let Some(segment) = segments.next() {
        let Some((key, item)) = table.get_key_value(segment) else {
            break;
        };
        found = line(key.span()).or(found);
        if let Item::ArrayOfTables(tables) = item {
            let Some(Ok(index)) = segments.next().map(|index| index.parse::<usize>()) else {
                break;
            };
            let Some(entry) = tables.get(index) else {
                break;
            };
            found = line(entry.span()).or(found);
            table = entry;
            continue;
        }
        let Some(next) = item.as_table_like() else {
            break;
        };
        table = next;
    }
    found
}

/// The line `path` starts on, or the first line when it was not found.
pub(crate) fn line_of(lines: &Lines, path: &[&str]) -> usize {
    let key: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    lines.get(&key).copied().unwrap_or(1)
}
