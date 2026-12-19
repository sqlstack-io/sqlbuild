//! What changed in a changed node, from its stored definitions before and after: its source text, compiled SQL, config and columns.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::snapshots::models::{ColumnChange, PublishedChange};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decompress::decompress;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;

/// The parts of a definition whose change `detail` names, by the source hash or definition key that holds each.
const NAMED_PARTS: [(&str, &str); 3] = [
    ("SQL", "raw_sql"),
    ("Python", "python_source"),
    ("config", "config"),
];

/// Each stored definition before or after a changed node in the newest `$3` publications, by node hash.
pub(crate) async fn changed_definitions(
    transaction: ControlTransaction,
    scope: Vec<Parameter>,
) -> Result<(ControlTransaction, BTreeMap<String, Value>), ControlError> {
    let changed = "SELECT c.before_hash, c.after_hash FROM sqb_snapshot_changes c WHERE c.change_kind='changed' \
         AND c.subject_key NOT LIKE 'role:%' AND c.snapshot_id IN (SELECT s.snapshot_id FROM sqb_snapshots s \
         WHERE s.location_id=$1 AND s.target=$2 ORDER BY s.generation DESC LIMIT $3)";
    let body = transaction.hex_column("d.body");
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT d.node_hash, {body} AS body FROM sqb_node_definitions d WHERE d.node_hash IN \
             (SELECT before_hash FROM ({changed}) b UNION SELECT after_hash FROM ({changed}) a)"
        ),
        scope,
    )
    .await?;
    let mut definitions: BTreeMap<String, Value> = BTreeMap::new();
    for row in rows {
        let definition: Value = serde_json::from_slice(&decompress(&row["body"])?)
            .map_err(|error| ControlError::Invalid(format!("stored node definition: {error}")))?;
        if let Some(hash) = row["node_hash"].as_str() {
            definitions.insert(hash.to_owned(), definition);
        }
    }
    Ok((transaction, definitions))
}

/// `change` with what changed between its definitions `before` and `after`, each `{kind, definition, sources}` as stored.
pub(crate) fn with_detail(
    change: PublishedChange,
    (before, after): (&Value, &Value),
) -> PublishedChange {
    let source = |definition: &Value, kind: &str| definition["sources"][kind].clone();
    let compiled_only = !source(after, "raw_sql").is_null()
        && source(before, "raw_sql") == source(after, "raw_sql")
        && source(before, "compiled_sql") != source(after, "compiled_sql");
    let changed: Vec<&str> = NAMED_PARTS
        .iter()
        .filter(|(_, key)| {
            source(before, key) != source(after, key)
                || before["definition"][key] != after["definition"][key]
        })
        .map(|(part, _)| *part)
        .collect();
    PublishedChange {
        compiled_only,
        detail: changed_parts(&changed),
        columns: column_changes(
            &before["definition"]["columns"],
            &after["definition"]["columns"],
        ),
        ..change
    }
}

/// `SQL changed`, `SQL and config changed` or `SQL, Python and config changed`, capitalized; `None` for no parts.
fn changed_parts(parts: &[&str]) -> Option<String> {
    let (last, rest) = parts.split_last()?;
    let listed = match rest {
        [] => (*last).to_owned(),
        _ => format!("{} and {last}", rest.join(", ")),
    };
    let mut letters = listed.chars();
    let first: String = letters.next()?.to_uppercase().collect();
    Some(format!("{first}{} changed", letters.as_str()))
}

/// Columns of `after` that are new or retyped, then columns of `before` that are gone, each by name.
fn column_changes(before: &Value, after: &Value) -> Vec<ColumnChange> {
    let (old, new) = (column_types(before), column_types(after));
    let mut changes: Vec<ColumnChange> = Vec::new();
    for (name, data_type) in &new {
        let (change_kind, detail) = match old.get(name) {
            None => ("added", data_type.clone()),
            Some(was) if was != data_type => ("changed", format!("{was} → {data_type}")),
            Some(_) => continue,
        };
        changes.push(ColumnChange {
            name: name.clone(),
            change_kind: change_kind.into(),
            detail,
        });
    }
    for (name, data_type) in old.into_iter().filter(|(name, _)| !new.contains_key(name)) {
        changes.push(ColumnChange {
            name,
            change_kind: "removed".into(),
            detail: data_type,
        });
    }
    changes
}

/// Each column's type by name, from a definition's `columns` list of `{name, type}`; an untyped column's type is empty.
fn column_types(columns: &Value) -> BTreeMap<String, String> {
    let mut types: BTreeMap<String, String> = BTreeMap::new();
    for column in columns.as_array().into_iter().flatten() {
        if let Some(name) = column["name"].as_str() {
            let data_type = column["type"].as_str().unwrap_or_default();
            types.insert(name.to_owned(), data_type.to_owned());
        }
    }
    types
}
