//! The rules that combine column-level keys with a `keys (primary [...], foreign [...])` block.

use std::collections::HashSet;

use crate::errors::ConfigError;
use crate::header_metadata::_helpers::text::{Site, entry, non_blank_text};
use crate::header_metadata::constants::{
    FOREIGN_COLUMNS_ENTRY, FOREIGN_FIELDS_ENTRY, FOREIGN_SHAPE, KEY_TARGET_CALLS,
    KEYS_FOREIGN_ENTRY, KEYS_PRIMARY_ENTRY, REFERENCES_TARGET_ARGUMENT,
};
use crate::header_metadata::models::{ForeignKey, ParsedColumn};
use crate::types::{AuthoredNode, NodeKind};

/// The `keys` block's entries, refusing any entry other than `primary` and `foreign`.
pub(crate) fn block_entries<N: AuthoredNode>(
    keys: &N,
    site: Site<'_>,
) -> Result<Vec<(N, N)>, ConfigError> {
    let block: Vec<(N, N)> = match keys.kind() {
        NodeKind::Null => return Ok(Vec::new()),
        NodeKind::Map => keys.entries(),
        _ => return Err(site.error("keys must be (primary [...], foreign [...])")),
    };
    let unknown = block
        .iter()
        .find(|(key, _)| !key.is_text(KEYS_PRIMARY_ENTRY) && !key.is_text(KEYS_FOREIGN_ENTRY));
    match unknown {
        Some((key, _)) => Err(site.error(&format!(
            "keys has unknown entry '{}'; it takes primary and foreign",
            key.python_str()
        ))),
        None => Ok(block),
    }
}

/// The one primary key, from a single `key primary` column or from `keys (primary [...])`.
pub(crate) fn primary_key<N: AuthoredNode>(
    columns: &[ParsedColumn<N>],
    declared: &[String],
    block: &[(N, N)],
    site: Site<'_>,
) -> Result<Vec<String>, ConfigError> {
    let marked: Vec<&str> = columns
        .iter()
        .zip(declared)
        .filter(|(column, _)| column.primary_key)
        .map(|(_, name)| name.as_str())
        .collect();
    if marked.len() > 1 {
        return Err(site
            .error(&format!(
                "marks columns {} with key primary, but a table has one primary key",
                quoted(&marked)
            ))
            .with_help(format!(
                "for a key over several columns, declare it once as keys (primary [{}])",
                marked.join(", ")
            )));
    }
    let listed: Option<Vec<String>> = entry(block, KEYS_PRIMARY_ENTRY)
        .map(|value| column_list(value, site, "keys primary", declared))
        .transpose()?;
    match (marked.first(), listed) {
        (Some(column), Some(_)) => Err(site
            .error(&format!(
                "declares its primary key twice: key primary on column '{column}' and keys \
                 (primary [...])"
            ))
            .with_help("keep one of the two declarations")),
        (Some(column), None) => Ok(vec![(*column).to_owned()]),
        (None, Some(listed)) => Ok(listed),
        (None, None) => Ok(Vec::new()),
    }
}

/// Every column's `references`, then each entry of `keys (foreign [...])`.
pub(crate) fn foreign_keys<N: AuthoredNode>(
    columns: &[ParsedColumn<N>],
    declared: &[String],
    block: &[(N, N)],
    site: Site<'_>,
) -> Result<Vec<ForeignKey>, ConfigError> {
    let mut foreign: Vec<ForeignKey> = Vec::new();
    for (column, name) in columns.iter().zip(declared) {
        if let Some(reference) = &column.references {
            foreign.push(ForeignKey {
                columns: vec![name.clone()],
                to: reference.to.text().unwrap_or_default().trim().to_owned(),
                fields: vec![reference.field.text().unwrap_or_default()],
            });
        }
    }
    let Some(value) = entry(block, KEYS_FOREIGN_ENTRY) else {
        return Ok(foreign);
    };
    if value.kind() != NodeKind::List {
        return Err(site.error(&format!("keys foreign {FOREIGN_SHAPE}")));
    }
    for item in value.items() {
        foreign.push(foreign_key(&item, site, declared)?);
    }
    Ok(foreign)
}

fn quoted(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<String>>()
        .join(", ")
}

/// A non-empty list of distinct column names, each one the table declares when `declared` is not empty.
fn column_list<N: AuthoredNode>(
    value: &N,
    site: Site<'_>,
    what: &str,
    declared: &[String],
) -> Result<Vec<String>, ConfigError> {
    let invalid = || site.error(&format!("{what} must be a non-empty list of column names"));
    if !matches!(value.kind(), NodeKind::List | NodeKind::Tuple) {
        return Err(invalid());
    }
    let names: Vec<String> = value
        .items()
        .iter()
        .map(non_blank_text)
        .collect::<Option<_>>()
        .ok_or_else(invalid)?;
    if names.is_empty() {
        return Err(invalid());
    }
    let mut seen: HashSet<String> = HashSet::new();
    for name in &names {
        if !seen.insert(name.to_lowercase()) {
            return Err(site.error(&format!("{what} names column '{name}' twice")));
        }
        if !declared.is_empty()
            && !declared
                .iter()
                .any(|column| column.eq_ignore_ascii_case(name))
        {
            return Err(site.error(&format!(
                "{what} names column '{name}', which the table does not declare"
            )));
        }
    }
    Ok(names)
}

/// One `(columns [...], to __ref("..."), fields [...])` entry of `keys (foreign [...])`.
fn foreign_key<N: AuthoredNode>(
    item: &N,
    site: Site<'_>,
    declared: &[String],
) -> Result<ForeignKey, ConfigError> {
    let shape = || site.error(&format!("keys foreign {FOREIGN_SHAPE}"));
    if item.kind() != NodeKind::Map {
        return Err(shape());
    }
    let entries: Vec<(N, N)> = item.entries();
    let (Some(columns), Some(to), Some(fields), 3) = (
        entry(&entries, FOREIGN_COLUMNS_ENTRY),
        entry(&entries, REFERENCES_TARGET_ARGUMENT),
        entry(&entries, FOREIGN_FIELDS_ENTRY),
        entries.len(),
    ) else {
        return Err(shape());
    };
    let to: String = to
        .text()
        .map(|text| text.trim().to_owned())
        .filter(|text| is_target_call(text))
        .ok_or_else(shape)?;
    let columns: Vec<String> = column_list(columns, site, "keys foreign columns", declared)?;
    let fields: Vec<String> = column_list(fields, site, "keys foreign fields", &[])?;
    if columns.len() != fields.len() {
        return Err(site.error(&format!(
            "keys foreign names {} columns but {} fields for {to}; list one field for each column",
            columns.len(),
            fields.len()
        )));
    }
    Ok(ForeignKey {
        columns,
        to,
        fields,
    })
}

/// Whether `text` is one `__ref(...)`, `__source(...)` or `__seed(...)` call.
pub(crate) fn is_target_call(text: &str) -> bool {
    let text: &str = text.trim();
    text.ends_with(')') && KEY_TARGET_CALLS.iter().any(|call| text.starts_with(call))
}
