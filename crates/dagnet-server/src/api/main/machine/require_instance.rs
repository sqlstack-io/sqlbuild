//! Named work and warehouse observations share the registered location/target boundary.

use uuid::Uuid;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub async fn require_instance(
    transaction: ControlTransaction,
    (location_id, session_id, target): (Uuid, Uuid, &str),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, rows) = query(transaction,
        "SELECT i.instance_id FROM {prefix}location_instances i JOIN {prefix}locations l ON l.location_id=i.location_id \
         WHERE i.instance_id=$1 AND i.location_id=$2 AND i.target=$3 AND l.archived_at IS NULL",
        vec![Parameter::Id(session_id), Parameter::Id(location_id), Parameter::Text(target.into())]).await?;
    if rows.is_empty() {
        return Err(ControlError::UnregisteredInstance(
            "this location process hasn't checked in for this target yet; it can ask again after its next check-in".into(),
        ));
    }
    Ok(transaction)
}
