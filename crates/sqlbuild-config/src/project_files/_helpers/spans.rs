//! The lines that sections, their entries and joined list items start on.

use crate::project_files::constants::{JOINED_RULE_LISTS, RULES_SECTION};
use toml_edit::{Document, Item, Key, TableLike};

/// A key path and the one-based line it starts on.
pub(crate) type Lines = Vec<(Vec<String>, usize)>;

fn line_at(text: &str, offset: usize) -> usize {
    text.get(..offset).unwrap_or(text).matches('\n').count() + 1
}

fn key_line(text: &str, key: Option<&Key>) -> usize {
    key.and_then(Key::span)
        .map_or(1, |span| line_at(text, span.start))
}

fn joined_items(text: &str, path: &[String], item: &Item) -> Lines {
    let Item::ArrayOfTables(tables) = item else {
        return Vec::new();
    };
    tables
        .iter()
        .enumerate()
        .map(|(index, table)| {
            let line = table.span().map_or(1, |span| line_at(text, span.start));
            let mut item_path = path.to_vec();
            item_path.push(index.to_string());
            (item_path, line)
        })
        .collect()
}

fn section_entries(text: &str, section: &str, entries: &dyn TableLike) -> Lines {
    let mut lines: Lines = Vec::new();
    for (key, item) in entries.iter() {
        let path = vec![section.to_owned(), key.to_owned()];
        lines.push((path.clone(), key_line(text, entries.key(key))));
        if section == RULES_SECTION && JOINED_RULE_LISTS.contains(&key) {
            lines.extend(joined_items(text, &path, item));
        }
    }
    lines
}

/// Each top-level section of `text`, each of its entries, and each joined `[rules]` list item, by line.
pub(crate) fn section_lines(text: &str) -> Lines {
    let Ok(document) = Document::parse(text.to_owned()) else {
        return Vec::new();
    };
    let root = document.as_table();
    let mut lines: Lines = Vec::new();
    for (section, item) in root.iter() {
        lines.push((vec![section.to_owned()], key_line(text, root.key(section))));
        if let Some(entries) = item.as_table_like() {
            lines.extend(section_entries(text, section, entries));
        }
    }
    lines
}

/// The line `path` starts on, or the first line when it was not found.
pub(crate) fn line_of(lines: &Lines, path: &[&str]) -> usize {
    lines
        .iter()
        .find(|(key, _)| key.iter().map(String::as_str).eq(path.iter().copied()))
        .map_or(1, |(_, line)| *line)
}
