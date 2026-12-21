//! A person sees a trigger's ticks only with view on every current node; an unknown trigger is refused alike.

use uuid::Uuid;

use crate::access::main::row_in_target::row_in_target;
use crate::access::models::TargetRow;
use crate::api::models::DefaultRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::main::ticks_in::ticks_in;
use dagnet_control::scheduler::models::TickRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlStore;

/// `None` when the trigger is not in this location and target; authorization runs first either way.
pub async fn list_person_ticks<A: dagnet_auth::access::types::AccessAction + Send + Sync>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target), (trigger_id, limit)): ((Uuid, &str), (Uuid, u32)),
    default_role: DefaultRole,
) -> Result<Option<Vec<TickRecord>>, ControlError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let Some(transaction) = row_in_target::<A>(
        store,
        (context, credentials),
        ((location_id, target), TargetRow::Trigger(trigger_id)),
        default_role,
    )
    .await?
    else {
        return Ok(None);
    };
    let (transaction, ticks) = ticks_in(transaction, trigger_id, limit).await?;
    commit(transaction).await?;
    Ok(Some(ticks))
}
