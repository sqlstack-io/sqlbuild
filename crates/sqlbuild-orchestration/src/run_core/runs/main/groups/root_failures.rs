//! `root_failures`: ordered by job, then node, each with what it held back; empty while no member has failed.

use crate::run_core::group_outcomes::models::JobGroupRootFailure;
use crate::run_core::runs::_helpers::groups::root_failures::group_root_failures;
use crate::run_core::runs::types::RunHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

/// Ordered by job, then node, each with what it held back; empty while no member has failed.
pub(crate) async fn root_failures<H: RunHost>(
    transaction: ControlTransaction,
    parent_id: Uuid,
) -> Result<(ControlTransaction, Vec<JobGroupRootFailure>), ControlError> {
    group_root_failures::<H>(transaction, parent_id).await
}
