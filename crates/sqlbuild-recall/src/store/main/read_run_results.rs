//! `read_run_results`: what one recorded run attempted, didn't finish (a stopped build's unreached nodes included) and skipped, the audits that failed it, and the settings it recorded.

use std::collections::BTreeSet;

use crate::store::_helpers::sqlite::checked;
use crate::store::errors::StoreError;
use crate::store::models::{RecallRunResults, SqliteStore};

/// The resources `run_id` attempted or skipped by outcome, with its unignored error-severity audit failures as `audit:<name>`, and the settings it recorded; an audit it didn't run, for a read the target lacked, is none of them.
pub fn read_run_results(store: &SqliteStore, run_id: &str) -> Result<RecallRunResults, StoreError> {
    let keys = |sql: &str| -> Result<BTreeSet<String>, StoreError> {
        let mut statement = checked(store.connection.prepare(sql), "read the run")?;
        checked(
            statement
                .query_map([run_id], |row| row.get(0))
                .and_then(Iterator::collect),
            "read the run",
        )
    };
    Ok(RecallRunResults {
        run_id: run_id.to_owned(),
        selected: keys(
            "SELECT DISTINCT resource_id FROM recall_events WHERE run_id = ?1 \
             AND resource_id IS NOT NULL AND event_type LIKE 'resource_attempt_%' \
             AND NOT (resource_kind = 'audit' AND resource_name IN \
             (SELECT audit_name FROM audit_results WHERE run_id = ?1 AND outcome = 'not_run'))",
        )?,
        failed: keys(
            "SELECT DISTINCT resource_id FROM recall_events WHERE run_id = ?1 \
             AND (event_type = 'resource_attempt_failed' OR (event_type = 'resource_attempt_skipped' \
             AND json_extract(payload, '$.skip_code') = 'stopped')) AND resource_id NOT IN \
             (SELECT resource_id FROM recall_events WHERE run_id = ?1 \
              AND event_type = 'resource_attempt_completed' AND resource_id IS NOT NULL) \
             UNION SELECT DISTINCT 'audit:' || audit_name FROM audit_results \
             WHERE run_id = ?1 AND outcome = 'error' AND ignored = 0",
        )?,
        skipped: keys(
            "SELECT DISTINCT resource_id FROM recall_events WHERE run_id = ?1 \
             AND event_type = 'resource_attempt_skipped' AND resource_id IS NOT NULL \
             AND coalesce(json_extract(payload, '$.skip_code'), '') <> 'stopped'",
        )?,
        settings: run_settings(store, run_id)?,
    })
}

/// The settings the invocation which ran `run_id` recorded; a store from before settings were recorded has none.
fn run_settings(store: &SqliteStore, run_id: &str) -> Result<Option<String>, StoreError> {
    let recorded: i64 = checked(
        store.connection.query_row(
            "SELECT count(*) FROM pragma_table_info('recall_invocations') WHERE name = 'settings'",
            [],
            |row| row.get(0),
        ),
        "read the run's settings",
    )?;
    if recorded == 0 {
        return Ok(None);
    }
    let mut statement = checked(
        store.connection.prepare(
            "SELECT settings FROM recall_invocations WHERE settings IS NOT NULL \
             AND invocation_id IN (SELECT invocation_id FROM recall_events WHERE run_id = ?1) \
             ORDER BY invocation_started_at LIMIT 1",
        ),
        "read the run's settings",
    )?;
    let settings: Vec<String> = checked(
        statement
            .query_map([run_id], |row| row.get(0))
            .and_then(Iterator::collect),
        "read the run's settings",
    )?;
    Ok(settings.into_iter().next())
}
