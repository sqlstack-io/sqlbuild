//! Admission depends on the most recent check-in across every instance of the target.
use crate::health::constants::LOCATION_SILENCE_SECONDS;
use crate::platform::models::LastCheckIn;
use chrono::TimeDelta;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// Refuse work for a target that isn't checking in, at once and saying since when; `what` is what it can't do.
pub async fn require_checking_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    what: &str,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let (transaction, rows) = query(
        transaction,
        "SELECT MAX(last_seen_at) AS last_seen_at FROM {prefix}location_instances WHERE location_id=$1 AND target=$2",
        vec![Parameter::Id(location_id), Parameter::Text(target.to_owned())],
    )
    .await?;
    let seen: Option<LastCheckIn> = rows.into_iter().next().map(decode_row).transpose()?;
    match seen.and_then(|seen| seen.last_seen_at) {
        Some(at) if now - at <= TimeDelta::seconds(LOCATION_SILENCE_SECONDS) => Ok(transaction),
        Some(at) => Err(ControlError::NotCheckingIn(format!(
            "The location isn't checking in (last check-in {} ago), so it can't {what}. Start it, then try again.",
            silence_words(now - at)
        ))),
        None => Err(ControlError::NotCheckingIn(format!(
            "The location hasn't checked in yet, so it can't {what}. Start it, then try again."
        ))),
    }
}

/// How long a location has been silent, short: `6m`, `3h`, `2d`.
fn silence_words(silence: TimeDelta) -> String {
    if silence < TimeDelta::hours(1) {
        format!("{}m", silence.num_minutes().max(1))
    } else if silence < TimeDelta::days(1) {
        format!("{}h", silence.num_hours())
    } else {
        format!("{}d", silence.num_days())
    }
}
