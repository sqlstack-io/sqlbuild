//! One page of a finished run's worker invocation, or the scheduler's decisions about it, as stored rows, for its location to copy into the target's Recall store.

use sqlbuild_recall::records::constants::SCHEDULER_INVOCATION_PREFIX;
use uuid::Uuid;

use crate::run_output::models::{RecallDeliveryCursor, RecallDeliveryPage};
use crate::runs::_helpers::recall_delivery::page::{owned, read_page};
use crate::runs::constants::RECALL_DELIVERY_TABLES;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
use sqlbuild_recall::schema::models::Table;

/// `None` when the invocation is not a finished run's of this location target, or none of its rows remain: for a `scheduler/<run>`, none of its delivered decisions. Rows are ordered by each table's key, so a page read again holds the same rows.
pub async fn recall_delivery_page(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    (invocation_id, after): (&str, Option<RecallDeliveryCursor>),
) -> Result<Option<RecallDeliveryPage>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, owned) = owned(transaction, (location_id, target), invocation_id).await?;
    if !owned {
        commit(transaction).await?;
        return Ok(None);
    }
    let start: RecallDeliveryCursor = after.unwrap_or(RecallDeliveryCursor {
        table: RECALL_DELIVERY_TABLES[0],
        offset: 0,
    });
    let (transaction, page) = read_page(transaction, invocation_id, start).await?;
    let scheduler: bool = invocation_id.starts_with(SCHEDULER_INVOCATION_PREFIX);
    commit(transaction).await?;
    let decisions: bool = page
        .records
        .iter()
        .any(|record| record.table == Table::Events);
    if after.is_none() && (page.records.is_empty() || !decisions && scheduler) {
        return Ok(None);
    }
    Ok(Some(RecallDeliveryPage {
        producer_version: page.producer_version.unwrap_or_default(),
        records: page.records,
        next: page.next,
    }))
}
