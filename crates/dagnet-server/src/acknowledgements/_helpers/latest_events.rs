//! An acknowledgement is its subject's latest acknowledging or withdrawing audit event.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::access::main::authorize_listing::authorize_listing;
use crate::acknowledgements::models::{AcknowledgementListing, LatestAcknowledgement};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Subjects whose latest event in the window acknowledges them, for a person who can list the runs.
pub(crate) async fn latest_acknowledgements<
    A: crate::acknowledgements::types::AcknowledgementHost,
>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    listing: AcknowledgementListing<'_>,
) -> Result<Vec<LatestAcknowledgement>, ControlError>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let AcknowledgementListing {
        location_id,
        target,
        default_role,
        events,
        window,
    } = listing;
    let (transaction, _) = authorize_listing::<A>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let since = window.map_or(DateTime::UNIX_EPOCH, |window| transaction.now - window);
    let (transaction, rows) = query(
        transaction,
        &events.listing_sql(),
        vec![
            Parameter::Time(since),
            Parameter::Text(location_id.to_string()),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    commit(transaction).await?;
    let mut latest: BTreeMap<String, Option<LatestAcknowledgement>> = BTreeMap::new();
    for row in rows {
        let scope = row["scope_json"].clone();
        let subject = scope[events.subject]
            .as_str()
            .ok_or_else(|| {
                ControlError::Schema(format!("acknowledgement without its {}", events.subject))
            })?
            .to_owned();
        let acknowledged_at: DateTime<Utc> = serde_json::from_value(row["occurred_at"].clone())
            .map_err(|error| ControlError::Schema(format!("acknowledgement time: {error}")))?;
        let event_id: Uuid = serde_json::from_value(row["event_id"].clone())
            .map_err(|error| ControlError::Schema(format!("acknowledgement event: {error}")))?;
        let marked =
            (row["action"].as_str() == Some(events.acknowledged)).then(|| LatestAcknowledgement {
                event_id,
                subject: subject.clone(),
                acknowledged_by: row["actor"].as_str().unwrap_or_default().into(),
                acknowledged_at,
                scope,
            });
        latest.insert(subject, marked);
    }
    Ok(latest.into_values().flatten().collect())
}
