//! Commit-scoped invalidations; authoritative records remain in their existing stores.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::main::{decode_row::decode_row, query::query};
use crate::store::models::{
    Change, ChangeMessage, ChangeTopic, ChangedScope, ControlTransaction, Parameter,
};

/// Weak entries do not keep deleted test databases or idle subscribers alive.
pub(crate) fn sqlite_changes(
    path: &Path,
) -> Result<broadcast::Sender<ChangeMessage>, ControlError> {
    static CHANNELS: OnceLock<Mutex<HashMap<PathBuf, broadcast::WeakSender<ChangeMessage>>>> =
        OnceLock::new();
    let path = path.canonicalize()?;
    let mut channels = CHANNELS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    channels.retain(|_, sender| sender.strong_count() > 0);
    if let Some(sender) = channels.get(&path).and_then(broadcast::WeakSender::upgrade) {
        return Ok(sender);
    }
    let (sender, _) = broadcast::channel(256);
    channels.insert(path, sender.downgrade());
    Ok(sender)
}

/// Each change's messages; the location and target of changed runs and triggers are read together, in at most one statement each.
pub(crate) async fn resolve_changes(
    mut transaction: ControlTransaction,
) -> Result<(ControlTransaction, BTreeSet<ChangeMessage>), ControlError> {
    let changes = std::mem::take(&mut transaction.changes);
    let runs: BTreeSet<Uuid> = changes
        .iter()
        .filter_map(|change| match change {
            Change::Run(id) | Change::RunProgress(id) => Some(*id),
            _ => None,
        })
        .collect();
    let triggers: BTreeSet<Uuid> = changes
        .iter()
        .filter_map(|change| match change {
            Change::Trigger(id) => Some(*id),
            _ => None,
        })
        .collect();
    let run_scopes;
    (transaction, run_scopes) = scopes(transaction, ("sqb_runs", "run_id"), &runs).await?;
    let trigger_scopes;
    (transaction, trigger_scopes) =
        scopes(transaction, ("sqb_triggers", "trigger_id"), &triggers).await?;
    let mut messages: BTreeSet<ChangeMessage> = BTreeSet::new();
    for change in changes {
        if change == Change::Credentials {
            messages.insert(ChangeMessage::CredentialsChanged);
            continue;
        }
        let scope = match &change {
            Change::Snapshot(location_id, target)
            | Change::NodeStatus(location_id, target)
            | Change::Attention(location_id, target)
            | Change::LocationHealth(location_id, target)
            | Change::WarehouseSync(location_id, target)
            | Change::LocationWork(location_id, target) => ChangedScope {
                location_id: *location_id,
                target: target.clone(),
            },
            Change::Run(id) | Change::RunProgress(id) => {
                let Some(scope) = run_scopes.get(id) else {
                    continue;
                };
                ChangedScope {
                    location_id: scope.location_id,
                    target: scope.target.clone(),
                }
            }
            Change::Trigger(id) => {
                let Some(scope) = trigger_scopes.get(id) else {
                    continue;
                };
                ChangedScope {
                    location_id: scope.location_id,
                    target: scope.target.clone(),
                }
            }
            Change::Credentials => continue,
        };
        let topics = match change {
            Change::Run(id) => vec![
                ChangeTopic::Runs,
                ChangeTopic::Run(id),
                ChangeTopic::NodeStatus,
            ],
            Change::RunProgress(id) => vec![ChangeTopic::Run(id), ChangeTopic::NodeStatus],
            Change::Trigger(_) => vec![ChangeTopic::Ticks],
            Change::Snapshot(..) => vec![ChangeTopic::Snapshot, ChangeTopic::NodeStatus],
            Change::NodeStatus(..) => vec![ChangeTopic::NodeStatus],
            Change::Attention(..) => vec![ChangeTopic::Runs],
            Change::LocationHealth(..) => vec![ChangeTopic::LocationHealth],
            Change::WarehouseSync(..) => vec![ChangeTopic::WarehouseSync],
            Change::LocationWork(..) => vec![ChangeTopic::LocationWork],
            Change::Credentials => continue,
        };
        for topic in topics {
            messages.insert(ChangeMessage::Changed {
                location_id: scope.location_id,
                target_hash: sha256_hex(scope.target.as_bytes()),
                topic,
            });
        }
    }
    if transaction.is_postgres() && !messages.is_empty() {
        let payloads = messages
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        (transaction, _) = query(
            transaction,
            "SELECT COUNT(pg_notify('sqb_changes_' || md5(current_schema()), payload)) AS notified \
             FROM jsonb_array_elements_text(CAST($1 AS JSONB)) AS changes(payload)",
            vec![Parameter::Json(json!(payloads))],
        )
        .await?;
    }
    Ok((transaction, messages))
}

/// The location and target of each of `ids` stored in `table`, keyed by its `column`, in one statement; an ID the table does not hold is absent.
async fn scopes(
    transaction: ControlTransaction,
    (table, column): (&str, &str),
    ids: &BTreeSet<Uuid>,
) -> Result<(ControlTransaction, BTreeMap<Uuid, ChangedScope>), ControlError> {
    if ids.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let listed = if transaction.is_postgres() {
        "SELECT CAST(jsonb_array_elements_text(CAST($1 AS JSONB)) AS UUID)"
    } else {
        "SELECT value FROM json_each($1)"
    };
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT {column} AS id, location_id, target FROM {table} WHERE {column} IN ({listed})"
        ),
        vec![Parameter::Json(json!(ids))],
    )
    .await?;
    let mut scopes: BTreeMap<Uuid, ChangedScope> = BTreeMap::new();
    for row in rows {
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| ControlError::Schema(format!("stored {column} is not text")))?;
        let id = Uuid::parse_str(id)
            .map_err(|error| ControlError::Schema(format!("stored {column}: {error}")))?;
        scopes.insert(id, decode_row(row)?);
    }
    Ok((transaction, scopes))
}
