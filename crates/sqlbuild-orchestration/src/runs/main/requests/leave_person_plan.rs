//! A person who leaves the page of their unfinished plan says so, which shortens how long it waits for them to come back.

use uuid::Uuid;

use crate::runs::_helpers::requests::plan::own_unfinished_plan;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter};

/// Note that the requester left the page of their unfinished plan `request_id`; reading it again undoes this. Nothing happens for a finished plan or anyone else's.
pub async fn leave_person_plan(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    plan: (Uuid, &str, Uuid),
) -> Result<(), ControlError> {
    write(store, |transaction| async move {
        let (transaction, own) = own_unfinished_plan(transaction, credentials, plan).await?;
        let Some((request_id, _)) = own else {
            return Ok((transaction, ()));
        };
        let now = transaction.now;
        let (transaction, _) = query(
            transaction,
            "UPDATE {prefix}location_work SET left_at=$2 WHERE request_id=$1 AND completed_at IS NULL",
            vec![Parameter::Id(request_id), Parameter::Time(now)],
        )
        .await?;
        Ok((transaction, ()))
    })
    .await
}
