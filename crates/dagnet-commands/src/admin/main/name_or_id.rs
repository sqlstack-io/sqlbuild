use dagnet_auth::credentials::main::identities::recorded_name::recorded_name;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
/// What `id` names, read before the change so that a failed read can't hide a committed one or its secret.
pub async fn name_or_id(store: &ControlStore, id: Uuid) -> Result<String, ControlError> {
    Ok(recorded_name(store, id)
        .await?
        .unwrap_or_else(|| id.to_string()))
}
