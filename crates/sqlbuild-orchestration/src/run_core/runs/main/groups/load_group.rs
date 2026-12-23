//! `load_group`: a group run, its snapshot's definitions and its members, read by the parent run's id.

use crate::run_core::runs::_helpers::groups::context::{RUN_COLUMNS, with_members};
use crate::run_core::runs::models::{JobGroupContext, JobGroupRun};
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

pub(crate) async fn load_group<H: RunHost>(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, JobGroupContext<H>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT {RUN_COLUMNS} FROM {{prefix}}runs r WHERE r.run_id=$1 AND r.kind='group'"),
        vec![Parameter::Id(parent_id)],
    )
    .await?;
    let parent: JobGroupRun<H::Request> = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("group run is missing".into()))?,
    )?;
    let (transaction, definitions) =
        H::definitions(transaction, parent.request_json.snapshot_id()).await?;
    with_members::<H>(transaction, (parent, definitions)).await
}
