use dagnet_store::store::types::Row;
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};
use uuid::Uuid;
/// The run a row that doesn't decode belongs to, read from its `run_id` alone; none, logged once, when even that can't be read, so the caller skips the row rather than stop. Such a row stays queued; only a hand-edited SQLite store can hold one, and a page of 100 of them in a row ends a claim pass early.
pub fn unreadable_run_id(row: &Row, detail: &str) -> Option<Uuid> {
    /// Stored rows already logged as unaddressable, by their raw run ID, so each is logged once per process.
    static UNADDRESSABLE_LOGGED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

    let raw = row.get("run_id").cloned().unwrap_or_default();
    if let Ok(run_id) = serde_json::from_value::<Uuid>(raw.clone()) {
        return Some(run_id);
    }
    let raw = raw.to_string();
    if UNADDRESSABLE_LOGGED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(raw.clone())
    {
        eprintln!(
            "a queued run row with run ID {raw} can't be read or addressed, so the scheduler skips it: {detail}"
        );
    }
    None
}
