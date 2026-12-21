use crate::platform::_helpers::candidates::candidates;
use crate::platform::main::work::{stalled_rows::stalled_rows, unread_plans::unread_plans};
use crate::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use uuid::Uuid;
pub(crate) async fn needs_writer<T: serde::de::DeserializeOwned>(
    kinds: &[&str],
    read: ControlTransaction,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<(ControlTransaction, bool), ControlError> {
    let now = read.now;
    let (read, rows) = candidates(kinds, read, location_id, poll).await?;
    if !rows.is_empty() {
        return Ok((read, true));
    }
    let (read, live) = query(read, "SELECT request_id FROM {prefix}location_work WHERE location_id=$1 AND target=$2 AND completed_at IS NULL AND expires_at>$3 LIMIT 1", vec![Parameter::Id(location_id), Parameter::Text(poll.target.clone()), Parameter::Time(now)]).await?;
    if live.is_empty() {
        return Ok((read, false));
    }
    let scope = Some((location_id, poll.target.as_str()));
    let (read, stalled) = stalled_rows::<T>(read, scope).await?;
    if !stalled.is_empty() {
        return Ok((read, true));
    }
    let (read, unread) = unread_plans(read, scope).await?;
    Ok((read, !unread.is_empty()))
}
