//! The result of appending a Recall fact.

use sqlbuild_recall::store::models::ConflictEvidence;

/// The first copy wins; duplicate events retain their original storage cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecallAppendOutcome {
    pub inserted: bool,
    pub storage_id: Option<i64>,
    pub conflict: Option<ConflictEvidence>,
}
