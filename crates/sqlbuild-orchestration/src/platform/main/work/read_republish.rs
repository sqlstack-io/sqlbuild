//! A republish's state as its requester or another person allowed to republish reads it; a request that joined another reads that one's.

use std::time::Duration;

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::platform::_helpers::location::republish_joins::joined_republish;
use crate::platform::_helpers::location::republish_status::republish_status;
use crate::platform::constants::{MAX_REPUBLISH_WAIT_SECONDS, REPUBLISH_POLL_MILLISECONDS};
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{RepublishState, RepublishStatus};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

/// The target's republish, read again until it finishes or `wait` (capped) seconds pass, each look authorized in its own read.
pub async fn read_republish(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (location_id, target, request_id): (Uuid, &str, Uuid),
    wait: u64,
) -> Result<Option<RepublishStatus>, ControlError> {
    let deadline =
        tokio::time::Instant::now() + Duration::from_secs(wait.min(MAX_REPUBLISH_WAIT_SECONDS));
    loop {
        let mut transaction = begin(store, TransactionMode::Read).await?;
        if let Some(principal_id) = credentials {
            (transaction, _) = authorize_person(
                transaction,
                (context, principal_id),
                &PermissionScope::action(Action::LocationRepublish, Some((location_id, target))),
                DefaultRole::None,
            )
            .await?;
        }
        let now = transaction.now;
        let (transaction, joined) =
            joined_republish(transaction, (location_id, target, request_id)).await?;
        let read_id: Uuid = joined.map_or(request_id, |(joined, _, _)| joined);
        let (transaction, record) =
            read_target_work(transaction, (location_id, target, read_id)).await?;
        commit(transaction).await?;
        let status: Option<RepublishStatus> =
            record.and_then(|record| republish_status(&record, now));
        let pending: bool = status
            .as_ref()
            .is_some_and(|status| status.state == RepublishState::Pending);
        let next = tokio::time::Instant::now() + Duration::from_millis(REPUBLISH_POLL_MILLISECONDS);
        if !pending || next > deadline {
            return Ok(status);
        }
        tokio::time::sleep_until(next).await;
    }
}
