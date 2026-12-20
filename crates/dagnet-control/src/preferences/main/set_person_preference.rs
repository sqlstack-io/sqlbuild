//! Set one of the signed-in person's preferences, on their own row only.

use uuid::Uuid;

use crate::preferences::constants::PREFERENCE_KEYS;
use crate::preferences::models::PreferenceUpdate;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::write::write;
use dagnet_store::store::models::{ControlStore, Parameter};

/// Set `principal`'s preference `key`; a key not in the allow-list is refused.
pub async fn set_person_preference(
    store: &ControlStore,
    principal: Uuid,
    (key, update): (&str, &PreferenceUpdate),
) -> Result<(), ControlError> {
    if !PREFERENCE_KEYS.contains(&key) {
        return Err(ControlError::Invalid(format!(
            "unknown preference '{key}'; known preferences: {}",
            PREFERENCE_KEYS.join(", ")
        )));
    }
    let parameters = vec![
        Parameter::Id(principal),
        Parameter::Text(key.to_owned()),
        Parameter::Text(update.value.to_string()),
    ];
    write(store, |transaction| async move {
        let (transaction, _) = query(
            transaction,
            "INSERT INTO {prefix}person_preferences (principal_id,preference_key,value) VALUES ($1,$2,$3) \
             ON CONFLICT (principal_id,preference_key) DO UPDATE SET value=excluded.value",
            parameters,
        )
        .await?;
        Ok((transaction, ()))
    })
    .await
}
