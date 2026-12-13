//! Changed nodes whose only difference is the Python code they run, and the modules that differ.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::constants::{CODE_IDENTITY_FIELD, CODE_MODULES_FIELD, PYTHON_CODE_KINDS};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::models::{CodeChanges, SnapshotInput, SnapshotNode};
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;
use crate::store::types::Row;

/// `code_changes` between the `current` snapshot and `input`, reading only changed Python nodes that record a code identity.
pub(crate) async fn previous_code_changes(
    transaction: ControlTransaction,
    current: Option<&Row>,
    input: &SnapshotInput,
    (previous, hashes): (&BTreeMap<String, String>, &BTreeMap<String, String>),
) -> Result<(ControlTransaction, CodeChanges), ControlError> {
    let Some(row) = current else {
        return Ok((transaction, CodeChanges::default()));
    };
    let keys: BTreeSet<String> = input
        .nodes
        .iter()
        .filter(|(key, node)| {
            PYTHON_CODE_KINDS.contains(&node.kind.as_str())
                && node.definition.get(CODE_IDENTITY_FIELD).is_some()
                && previous
                    .get(*key)
                    .is_some_and(|before| hashes.get(*key) != Some(before))
        })
        .map(|(key, _)| key.clone())
        .collect();
    if keys.is_empty() {
        return Ok((transaction, CodeChanges::default()));
    }
    let snapshot_id: Uuid = serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("stored snapshot id: {error}")))?;
    let (transaction, before) = read_snapshot_nodes(transaction, snapshot_id, &keys).await?;
    let after: BTreeMap<String, SnapshotNode> = keys
        .iter()
        .filter_map(|key| Some((key.clone(), input.nodes.get(key)?.clone())))
        .collect();
    Ok((transaction, code_changes(&before, &after)))
}

/// The Python nodes whose definitions differ only in code identity, and each differing module, added or removed only when no such node had it.
pub(crate) fn code_changes(
    previous: &BTreeMap<String, SnapshotNode>,
    current: &BTreeMap<String, SnapshotNode>,
) -> CodeChanges {
    let mut changes = CodeChanges::default();
    for (key, after) in current {
        let Some(before) = previous.get(key) else {
            continue;
        };
        let (Some(old), Some(new)) = (
            before.definition.get(CODE_IDENTITY_FIELD),
            after.definition.get(CODE_IDENTITY_FIELD),
        ) else {
            continue;
        };
        if before.kind != after.kind
            || !PYTHON_CODE_KINDS.contains(&after.kind.as_str())
            || without_identity(&before.definition) != without_identity(&after.definition)
        {
            continue;
        }
        changes.nodes.insert(key.clone());
        let (old, new) = (modules(old), modules(new));
        for path in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
            let pair = (old.get(path).cloned(), new.get(path).cloned());
            if pair.0 != pair.1 {
                let entry = changes.modules.entry(path.clone()).or_default();
                entry.0 = entry.0.take().or(pair.0);
                entry.1 = entry.1.take().or(pair.1);
            }
        }
    }
    changes
}

fn without_identity(definition: &Value) -> Value {
    let mut definition = definition.clone();
    if let Some(fields) = definition.as_object_mut() {
        fields.remove(CODE_IDENTITY_FIELD);
    }
    definition
}

fn modules(identity: &Value) -> BTreeMap<String, String> {
    let mut modules: BTreeMap<String, String> = BTreeMap::new();
    for (path, hash) in identity
        .get(CODE_MODULES_FIELD)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if let Some(hash) = hash.as_str() {
            modules.insert(path.clone(), hash.to_owned());
        }
    }
    modules
}
