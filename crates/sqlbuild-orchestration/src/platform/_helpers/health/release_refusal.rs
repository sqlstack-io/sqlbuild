//! A target's newest release refusal since it last checked in: why it stopped checking in, until it checks in again.

use uuid::Uuid;

use crate::credentials::models::ReleaseRefusal;
use crate::platform::constants::RELEASE_REFUSED;
use crate::store::errors::ControlError;
use crate::store::main::{decode_row::decode_row, query::query};
use crate::store::models::{ControlTransaction, Parameter};

/// The newest refusal of `location_id` after the target's newest check-in, or after the location was created when it never checked in.
pub(crate) async fn release_refusal(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Option<ReleaseRefusal>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT a.occurred_at AS refused_at, a.after_json ->> 'reason' AS reason FROM sqb_security_audit a \
         WHERE a.action=$1 AND a.scope_json ->> 'location_id'=$2 AND a.occurred_at > COALESCE(\
         (SELECT MAX(i.last_seen_at) FROM sqb_location_instances i WHERE i.location_id=$3 AND i.target=$4), \
         (SELECT l.created_at FROM sqb_locations l WHERE l.location_id=$3)) \
         ORDER BY a.occurred_at DESC LIMIT 1",
        vec![
            Parameter::Text(RELEASE_REFUSED.to_owned()),
            Parameter::Text(location_id.to_string()),
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
        ],
    )
    .await?;
    let refusal: Option<ReleaseRefusal> = rows.into_iter().next().map(decode_row).transpose()?;
    Ok((transaction, refusal))
}
