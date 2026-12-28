//! A person asks a location to compile and publish again; the request names them for the location, and joins a republish of the target still waiting to be claimed.

use crate::platform::types::StoredLocationWork;
use chrono::Duration;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::platform::constants::REPUBLISH_EXPIRY_SECONDS;
use crate::platform::main::work::enqueue_location_work::enqueue_location_work;
use crate::platform::models::LocationWorkRecord;
use crate::platform::models::{LocationWork, LocationWorkRequest};
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::platform::main::maintenance::require_checking_in::require_checking_in;
use dagnet_server::platform::main::republish::{
    join_republish::join_republish, joined_republish::joined_republish,
    waiting_republish::waiting_republish,
};
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_server::platform::models::PersonWorkRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Queue a republish of `target`, or join the one still waiting for a location to claim it; `false` when this request ID was already queued or joined by the same caller.
pub async fn request_republish(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (location_id, target): (Uuid, &str),
    request: &PersonWorkRequest,
) -> Result<bool, ControlError> {
    if target.trim().is_empty() || request.reason.trim().is_empty() {
        return Err(ControlError::Invalid(
            "a republish needs a target and a reason".into(),
        ));
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, context, requested_by) =
        requester(transaction, (context, credentials), (location_id, target)).await?;
    let work = LocationWorkRequest {
        request_id: request.request_id,
        location_id,
        target: target.to_owned(),
        reason: request.reason.clone(),
        work: LocationWork::Republish { requested_by },
    };
    let (transaction, previous) =
        read_location_work::<StoredLocationWork>(transaction, request.request_id).await?;
    if let Some(previous) = previous {
        if previous.record.request_json != work || previous.record.requested_by != context.actor {
            return Err(ControlError::Invalid(
                "location work ID already has different content or actor".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let (transaction, joined) = joined_republish(transaction, request.request_id).await?;
    if let Some(joined) = joined {
        if joined.actor != context.actor
            || joined.reason != request.reason
            || joined.scope != (location_id, target.to_owned())
        {
            return Err(ControlError::Invalid(
                "location work ID already has different content or actor".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let transaction = require_checking_in(transaction, (location_id, target), "publish").await?;
    let (transaction, waiting) =
        waiting_republish::<LocationWorkRecord>(transaction, (location_id, target)).await?;
    if let Some(waiting) = waiting {
        commit(
            join_republish(
                transaction,
                &context,
                (location_id, target),
                (work.request_id, waiting, &work),
            )
            .await?,
        )
        .await?;
        return Ok(true);
    }
    commit(
        enqueue_location_work(
            transaction,
            &context,
            &work,
            Duration::seconds(REPUBLISH_EXPIRY_SECONDS),
        )
        .await?,
    )
    .await?;
    Ok(true)
}

/// Who asks: a person once authorized to republish, by name, or the trusted owner by its actor.
async fn requester(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, AuditContext, String), ControlError> {
    let requester = match credentials {
        Some(principal_id) => {
            let (transaction, context) = authorize_person(
                transaction,
                (context, principal_id),
                &PermissionScope::action(Action::LocationRepublish, Some((location_id, target))),
                DefaultRole::None,
            )
            .await?;
            let (transaction, rows) = query(
                transaction,
                "SELECT name FROM sqb_principals WHERE principal_id=$1",
                vec![Parameter::Id(principal_id)],
            )
            .await?;
            let name: String = rows
                .first()
                .and_then(|row| row["name"].as_str())
                .map_or_else(|| context.actor.clone(), str::to_owned);
            (transaction, context, name)
        }
        None => (transaction, context.clone(), context.actor.clone()),
    };
    Ok(requester)
}
