//! A republish's state as its requester or another person allowed to republish reads it; a request that joined another reads that one's.

use std::time::Duration;

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::platform::_helpers::location::republish_joins::{JoinedRequest, joined_republish};
use crate::platform::_helpers::location::republish_status::republish_status;
use crate::platform::_helpers::location::work_stall::fence_stall;
use crate::platform::constants::{MAX_REPUBLISH_WAIT_SECONDS, REPUBLISH_POLL_MILLISECONDS};
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{RepublishState, RepublishStatus};
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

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
        let (transaction, joined) = joined_republish(transaction, request_id).await?;
        let joined = joined.filter(|joined| joined.scope == (location_id, target.to_owned()));
        let read_id: Uuid = joined.as_ref().map_or(request_id, |joined| joined.joined);
        let (transaction, record, stalled) =
            read_target_work(transaction, (location_id, target, read_id)).await?;
        commit(transaction).await?;
        if stalled
            && record
                .as_ref()
                .is_some_and(|record| republish_status(record, now).is_some())
        {
            fence_stall(store, (location_id, target, read_id)).await?;
            continue;
        }
        let status: Option<RepublishStatus> = record
            .and_then(|record| republish_status(&record, now))
            .map(|status| as_asked(status, request_id, joined));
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

/// `status` as the request that joined it reads it: the republish's progress and outcome, under the caller's own ID, name and reason, so it shows nothing of whoever asked first.
fn as_asked(
    status: RepublishStatus,
    request_id: Uuid,
    joined: Option<JoinedRequest>,
) -> RepublishStatus {
    let Some(joined) = joined else {
        return status;
    };
    RepublishStatus {
        request_id,
        requested_by: joined.requested_by,
        reason: joined.reason,
        ..status
    }
}
