//! Commit-scoped invalidations; authoritative records remain in their existing stores.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use sqlbuild_recall::records::main::sha256_hex::sha256_hex;
use tokio::sync::broadcast;

use crate::changes::models::{Change, ChangeMessage, ChangeTopic, ChangedScope};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ChangeKey, ControlTransaction, Parameter};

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

/// The messages `keys`, the changes `transaction` made, send to subscribers.
pub(crate) async fn change_messages(
    mut transaction: ControlTransaction,
    keys: BTreeSet<ChangeKey>,
) -> Result<(ControlTransaction, BTreeSet<ChangeMessage>), ControlError> {
    let mut messages: BTreeSet<ChangeMessage> = BTreeSet::new();
    for key in keys {
        let change: Change = serde_json::from_str(&key.0)
            .map_err(|error| ControlError::Invalid(format!("recorded change: {error}")))?;
        if change == Change::Credentials {
            messages.insert(ChangeMessage::CredentialsChanged);
            continue;
        }
        let scope = match &change {
            Change::Snapshot(location_id, target)
            | Change::NodeStatus(location_id, target)
            | Change::Attention(location_id, target)
            | Change::LocationHealth(location_id, target)
            | Change::WarehouseSync(location_id, target) => ChangedScope {
                location_id: *location_id,
                target: target.clone(),
            },
            Change::Run(id) | Change::RunProgress(id) | Change::Trigger(id) => {
                let sql = if matches!(change, Change::Trigger(_)) {
                    "SELECT location_id, target FROM {prefix}triggers WHERE trigger_id=$1"
                } else {
                    "SELECT location_id, target FROM {prefix}runs WHERE run_id=$1"
                };
                let rows;
                (transaction, rows) = query(transaction, sql, vec![Parameter::Id(*id)]).await?;
                let Some(row) = rows.into_iter().next() else {
                    continue;
                };
                decode_row(row)?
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
    Ok((transaction, messages))
}
