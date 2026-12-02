//! An ad-hoc janitor keeps at least as much as the project's `[janitor]` settings: lowering them belongs in reviewed config.

use std::collections::BTreeMap;

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::constants::JANITOR_DOCUMENT;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

/// Each ad-hoc janitor flag that can only keep more, its project setting and how it reads in a refusal.
const BOUNDS: [(&str, &str, &str); 2] = [
    ("retention_days", "--retention-days", "fewer days"),
    (
        "direct_state_history_versions",
        "--direct-state-history-versions",
        "fewer versions",
    ),
];

/// Why the janitor's `settings` clean up more than the project published in `snapshot_id`, or `None` when they keep as much or more.
pub(crate) async fn janitor_beyond_project(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    settings: &BTreeMap<String, Value>,
) -> Result<(ControlTransaction, Option<String>), ControlError> {
    let requested: Vec<(&str, &str, &str, i64)> = BOUNDS
        .iter()
        .filter_map(|(key, flag, less)| {
            settings
                .get(*key)
                .and_then(Value::as_i64)
                .map(|value| (*key, *flag, *less, value))
        })
        .collect();
    if requested.is_empty() {
        return Ok((transaction, None));
    }
    let (transaction, documents) =
        read_snapshot_documents(transaction, snapshot_id, Some(&[JANITOR_DOCUMENT])).await?;
    let Some(project) = documents.get(JANITOR_DOCUMENT) else {
        return Ok((
            transaction,
            Some(
                "this publication has no janitor settings to compare with; republish the location"
                    .into(),
            ),
        ));
    };
    for (key, flag, less, value) in requested {
        let configured = project[key].as_i64().ok_or_else(|| {
            ControlError::Schema(format!("published janitor setting {key} is not a number"))
        })?;
        if value < configured {
            return Ok((
                transaction,
                Some(format!(
                    "{flag} {value} keeps {less} than the project's [janitor] {key} of {configured}; \
                     an ad-hoc janitor can only keep more, so change {key} in the project to clean up sooner"
                )),
            ));
        }
    }
    Ok((transaction, None))
}
