//! What a published republish served: each discovered set against the snapshot before it, and each expected tag value.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::discovered_sets::constants::DISCOVERED_DOCUMENT;
use crate::discovered_sets::main::discovered_readback::discovered_readback;
use crate::discovered_sets::main::result_changed::result_changed;
use crate::discovered_sets::models::DiscoveredSetStatus;
use crate::discovered_sets::types::DiscoveredSets;
use crate::platform::_helpers::location::republish_status::republish_status;
use crate::platform::models::{
    LocationWork, LocationWorkRecord, RepublishExpectation, RepublishExpectationResult,
    RepublishSetResult, RepublishStatus,
};
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// `record` as a republish's status at `now`, with its sets and expectations once it published; `None` for other work.
pub(crate) async fn republish_read(
    transaction: ControlTransaction,
    record: &LocationWorkRecord,
    now: DateTime<Utc>,
) -> Result<(ControlTransaction, Option<RepublishStatus>), ControlError> {
    let (LocationWork::Republish { expect, .. }, Some(status)) =
        (&record.request_json.work, republish_status(record, now))
    else {
        return Ok((transaction, None));
    };
    let (transaction, status) = with_set_results(transaction, status, expect).await?;
    Ok((transaction, Some(status)))
}

/// `status` with its sets and expectations once it published; unchanged otherwise.
async fn with_set_results(
    transaction: ControlTransaction,
    mut status: RepublishStatus,
    expect: &[RepublishExpectation],
) -> Result<(ControlTransaction, RepublishStatus), ControlError> {
    let (Some(snapshot_id), Some(generation)) = (status.snapshot_id, status.generation) else {
        return Ok((transaction, status));
    };
    let (transaction, published) = snapshot_sets(transaction, snapshot_id).await?;
    let (transaction, rows) = query(
        transaction,
        "SELECT snapshot_id FROM sqb_snapshots WHERE location_id=$1 AND target=$2 AND generation<$3 \
         ORDER BY generation DESC LIMIT 1",
        vec![
            Parameter::Id(status.location_id),
            Parameter::Text(status.target.clone()),
            Parameter::Integer(generation),
        ],
    )
    .await?;
    let previous_id: Option<Uuid> = rows
        .first()
        .map(|row| serde_json::from_value(row["snapshot_id"].clone()))
        .transpose()
        .map_err(|error| ControlError::Schema(error.to_string()))?;
    let (transaction, previous) = match previous_id {
        Some(previous_id) => snapshot_sets(transaction, previous_id).await?,
        None => (transaction, DiscoveredSets::new()),
    };
    status.sets = set_results(&published, &previous);
    status.expectations = expectation_results(expect, &status.sets);
    Ok((transaction, status))
}

/// The discovered sets a snapshot saved; empty when it saved none.
pub(crate) async fn snapshot_sets(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
) -> Result<(ControlTransaction, DiscoveredSets), ControlError> {
    let (transaction, documents) =
        read_snapshot_documents(transaction, snapshot_id, Some(&[DISCOVERED_DOCUMENT])).await?;
    let sets: DiscoveredSets = match documents.get(DISCOVERED_DOCUMENT) {
        Some(document) => serde_json::from_value(document.clone()).map_err(|error| {
            ControlError::Invalid(format!(
                "the snapshot's discovered sets are unreadable: {error}"
            ))
        })?,
        None => DiscoveredSets::new(),
    };
    Ok((transaction, sets))
}

/// Each published set with its status, whether it changed since `previous`, and the tags it serves.
fn set_results(published: &DiscoveredSets, previous: &DiscoveredSets) -> Vec<RepublishSetResult> {
    discovered_readback(published, &BTreeMap::new())
        .into_iter()
        .map(|readback| RepublishSetResult {
            changed: result_changed(previous.get(&readback.name), &published[&readback.name]),
            name: readback.name,
            status: readback.status,
            error: readback.error,
            tags: readback.tags,
        })
        .collect()
}

/// Each expectation against `sets`: met only when its set is `ok` and serves the expected value.
fn expectation_results(
    expect: &[RepublishExpectation],
    sets: &[RepublishSetResult],
) -> Vec<RepublishExpectationResult> {
    expect
        .iter()
        .map(|expectation| {
            let set = sets.iter().find(|set| set.name == expectation.set);
            let actual: Option<String> =
                set.and_then(|set| set.tags.get(&expectation.tag).cloned());
            let error: Option<String> = match set {
                None => Some("the set isn't in the published snapshot".to_owned()),
                Some(set) => match set.status {
                    DiscoveredSetStatus::Ok => None,
                    DiscoveredSetStatus::Failed => Some(format!(
                        "the set's discovery failed, so it kept its last good items: {}",
                        set.error.as_deref().unwrap_or("no error was recorded")
                    )),
                    DiscoveredSetStatus::Never => Some("the set's discovery never ran".to_owned()),
                },
            };
            RepublishExpectationResult {
                met: error.is_none() && actual.as_deref() == Some(expectation.value.as_str()),
                set: expectation.set.clone(),
                tag: expectation.tag.clone(),
                expected: expectation.value.clone(),
                actual,
                error,
            }
        })
        .collect()
}
