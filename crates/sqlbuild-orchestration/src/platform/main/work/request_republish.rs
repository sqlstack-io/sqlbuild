//! A person asks a location to compile and publish again; the request names them for the location.

use chrono::Duration;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::platform::_helpers::location::liveness::require_checking_in;
use crate::platform::_helpers::location::republish_sets::snapshot_sets;
use crate::platform::constants::REPUBLISH_EXPIRY_SECONDS;
use crate::platform::main::work::enqueue_location_work::enqueue_location_work;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{
    LocationWork, LocationWorkRequest, RepublishExpectation, RepublishRequest,
};
use crate::snapshots::main::reads::read_current_record::read_current_record;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// Queue a republish of `target`; `false` when this request ID was already queued by the same caller.
pub async fn request_republish(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Option<Uuid>),
    (location_id, target): (Uuid, &str),
    request: &RepublishRequest,
) -> Result<bool, ControlError> {
    if target.trim().is_empty() || request.reason.trim().is_empty() {
        return Err(ControlError::Invalid(
            "a republish needs a target and a reason".into(),
        ));
    }
    if request.expect.iter().any(|expectation| {
        [&expectation.set, &expectation.tag]
            .iter()
            .any(|text| text.trim().is_empty())
    }) {
        return Err(ControlError::Invalid(
            "each expectation needs a set and a tag".into(),
        ));
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, context, requested_by) =
        requester(transaction, (context, credentials), (location_id, target)).await?;
    let transaction =
        refuse_unknown_sets(transaction, (location_id, target), &request.expect).await?;
    let work = LocationWorkRequest {
        request_id: request.request_id,
        location_id,
        target: target.to_owned(),
        reason: request.reason.clone(),
        work: LocationWork::Republish {
            requested_by,
            expect: request.expect.clone(),
        },
    };
    let (transaction, previous) = read_location_work(transaction, request.request_id).await?;
    if let Some(previous) = previous {
        if previous.record.request_json != work || previous.record.requested_by != context.actor {
            return Err(ControlError::Invalid(
                "location work ID already has different content or actor".into(),
            ));
        }
        commit(transaction).await?;
        return Ok(false);
    }
    let transaction = require_checking_in(transaction, (location_id, target), "publish").await?;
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

/// Refuse an expectation naming a set the target's current snapshot doesn't have; with no snapshot yet, nothing is refused.
async fn refuse_unknown_sets(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    expect: &[RepublishExpectation],
) -> Result<ControlTransaction, ControlError> {
    if expect.is_empty() {
        return Ok(transaction);
    }
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let Some(snapshot) = snapshot else {
        return Ok(transaction);
    };
    let (transaction, sets) = snapshot_sets(transaction, snapshot.snapshot_id).await?;
    if let Some(unknown) = expect
        .iter()
        .find(|expectation| !sets.contains_key(&expectation.set))
    {
        let known: Vec<&str> = sets.keys().map(String::as_str).collect();
        return Err(ControlError::Invalid(format!(
            "--expect names set '{}', which {target} doesn't discover; its sets are: {}",
            unknown.set,
            if known.is_empty() {
                "none".to_owned()
            } else {
                known.join(", ")
            }
        )));
    }
    Ok(transaction)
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
