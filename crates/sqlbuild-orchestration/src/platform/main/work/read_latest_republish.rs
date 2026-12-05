//! A target's newest republish, whoever asked for it, as anyone who may view the target reads it.

use uuid::Uuid;

use crate::authorization::main::decisions::begin_authorized::begin_authorized;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::platform::_helpers::location::republish_sets::republish_read;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::RepublishStatus;
use crate::store::errors::ControlError;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// The newest republish of the target, with its sets and expectations once published; `None` before any.
pub async fn read_latest_republish(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<Option<RepublishStatus>, ControlError> {
    let (transaction, _) = begin_authorized(
        (store, TransactionMode::Read),
        credentials,
        &PermissionScope::action(Action::View, Some((location_id, target))),
        default_role,
    )
    .await?;
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT request_id FROM sqb_location_work WHERE location_id=$1 AND target=$2 \
         AND request_json->'work'->>'kind'='republish' ORDER BY requested_at DESC, request_id DESC LIMIT 1",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    let Some(row) = rows.first() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let request_id: Uuid = serde_json::from_value(row["request_id"].clone())
        .map_err(|error| ControlError::Schema(error.to_string()))?;
    let (transaction, record) =
        read_target_work(transaction, (location_id, target, request_id)).await?;
    let (transaction, status) = match record {
        Some(record) => republish_read(transaction, &record, now).await?,
        None => (transaction, None),
    };
    commit(transaction).await?;
    Ok(status)
}
