//! Keep the scheduler's checkpoint on a serving restart, never on an explicit publication.
use crate::discovered_sets::constants::{DISCOVERED_DOCUMENT, DISCOVERY_CLOCKS};
use crate::releases::main::client_release::client_release;
use crate::snapshots::_helpers::preparation::prepare_snapshot;
use crate::snapshots::models::SnapshotInput;
use crate::snapshots::types::CalendarPublication;
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::{client_response::client_response, connect_client::connect_client};
use dagnet_server::platform::models::SnapshotRecord;

/// Compare the full manifest with only the evaluated dates and clock-derived boundaries restored.
pub async fn resume_calendar_snapshot(
    server_url: &str,
    bearer: &str,
    input: &SnapshotInput,
) -> Result<Option<SnapshotRecord>, ClientError> {
    let connection = connect_client(server_url, bearer, client_release())?;
    let url = connection.endpoint(&[
        "api",
        "locations",
        &input.location_id.to_string(),
        "targets",
        &input.target,
        "calendars",
        "publication",
    ])?;
    let Some(publication) =
        client_response::<Option<CalendarPublication>>(connection.client.get(url)).await?
    else {
        return Ok(None);
    };
    matching_generation(input, publication)
}

fn matching_generation(
    input: &SnapshotInput,
    (record, prior): CalendarPublication,
) -> Result<Option<SnapshotRecord>, ClientError> {
    if record.generation.checked_add(1) != Some(input.generation)
        || !prior.contains_key("calendar_renewals")
    {
        return Ok(None);
    }
    let mut renewals = input.documents["calendar_renewals"].clone();
    let mut triggers = input.documents["triggers"].clone();
    let Some(entries) = renewals.as_object_mut() else {
        return Ok(None);
    };
    for (name, renewal) in entries {
        let old = &prior["calendar_renewals"][name];
        if old["callback"] != renewal["callback"] {
            return Ok(None);
        }
        renewal["evaluated_through"] = old["evaluated_through"].clone();
        for key in ["schedule", "starts_at"] {
            triggers[name][key] = prior["triggers"][name][key].clone();
        }
    }
    let mut discovered = input.documents.get(DISCOVERED_DOCUMENT).cloned();
    if let Some(sets) = discovered
        .as_mut()
        .and_then(serde_json::Value::as_object_mut)
    {
        let Some(previous) = prior.get(DISCOVERED_DOCUMENT) else {
            return Ok(None);
        };
        for (name, set) in sets {
            for field in DISCOVERY_CLOCKS {
                if let Some(clock) = set.get_mut(field) {
                    *clock = previous[name][field].clone();
                }
            }
        }
    }
    let documents = input.documents.iter().map(|(key, value)| {
        (
            key,
            match key.as_str() {
                "calendar_renewals" => &renewals,
                "triggers" => &triggers,
                DISCOVERED_DOCUMENT => discovered.as_ref().unwrap_or(value),
                _ => value,
            },
        )
    });
    let candidate = prepare_snapshot(input, documents)
        .map_err(|_| ClientError::Configuration("invalid calendar snapshot"))?;
    Ok((candidate.manifest_digest == record.manifest_digest).then_some(record))
}
