//! The signed-in person's preferences, from their own rows only, skipping keys a newer release set.

use uuid::Uuid;

use crate::preferences::constants::JOB_GRAPH_FOLDERS;
use crate::preferences::models::{PersonPreferences, PreferenceRow};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::read_records::read_records;
use dagnet_store::store::models::{ControlStore, Parameter};

/// `principal`'s preferences, each at its default until they set it.
pub async fn read_person_preferences(
    store: &ControlStore,
    principal: Uuid,
) -> Result<PersonPreferences, ControlError> {
    let rows: Vec<PreferenceRow> = read_records(
        store,
        "SELECT preference_key,value FROM {prefix}person_preferences WHERE principal_id=$1",
        vec![Parameter::Id(principal)],
    )
    .await?;
    let mut preferences = PersonPreferences::default();
    for row in rows {
        if row.preference_key != JOB_GRAPH_FOLDERS {
            continue;
        }
        preferences.job_graph_folders = serde_json::from_str(&row.value).map_err(|error| {
            ControlError::Invalid(format!(
                "stored preference '{}' is not true or false: {error}",
                row.preference_key
            ))
        })?;
    }
    Ok(preferences)
}
