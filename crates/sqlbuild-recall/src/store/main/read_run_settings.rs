//! `read_run_settings`: the run settings the command behind one recorded run recorded.

use crate::store::_helpers::sqlite::checked;
use crate::store::errors::StoreError;
use crate::store::models::SqliteStore;

/// The settings object, as JSON text, that the invocation which ran `run_id` recorded; `None` when it recorded none, as before settings were recorded or with `recall.record_settings` off.
pub fn read_run_settings(store: &SqliteStore, run_id: &str) -> Result<Option<String>, StoreError> {
    let recorded: bool = checked(
        store.connection.query_row(
            "SELECT count(*) FROM pragma_table_info('recall_invocations') WHERE name = 'settings'",
            [],
            |row| row.get::<_, i64>(0),
        ),
        "read the run's settings",
    )? > 0;
    if !recorded {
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
