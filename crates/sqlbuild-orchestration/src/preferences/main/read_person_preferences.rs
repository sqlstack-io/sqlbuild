//! The signed-in person's preferences, read from their own rows only.

use uuid::Uuid;

use crate::preferences::constants::JOB_GRAPH_FOLDERS;
use crate::preferences::models::{PersonPreferences, PreferenceRow};
use crate::store::errors::ControlError;
use crate::store::main::read_records::read_records;
use crate::store::models::{ControlStore, Parameter};

/// `principal`'s preferences, each at its default until they set it.
pub async fn read_person_preferences(
    store: &ControlStore,
    principal: Uuid,
) -> Result<PersonPreferences, ControlError> {
    let rows: Vec<PreferenceRow> = read_records(
        store,
        "SELECT preference_key,value FROM sqb_person_preferences WHERE principal_id=$1",
        vec![Parameter::Id(principal)],
    )
    .await?;
    let mut preferences = PersonPreferences::default();
    for row in rows {
        let value: bool = serde_json::from_str(&row.value).map_err(|error| {
            ControlError::Invalid(format!(
                "stored preference '{}' is not true or false: {error}",
                row.preference_key
            ))
        })?;
        match row.preference_key.as_str() {
            JOB_GRAPH_FOLDERS => preferences.job_graph_folders = value,
            other => {
                return Err(ControlError::Invalid(format!(
                    "stored preference '{other}' is not one this server knows"
                )));
            }
        }
    }
    Ok(preferences)
}
