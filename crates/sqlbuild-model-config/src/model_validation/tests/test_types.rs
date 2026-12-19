use crate::model_sinks::models::ModelSinkEntry;
use crate::model_validation::models::{RetentionOverride, TableTypeOverride, ValidationStop};
use crate::tests::test_types::Value;

/// One effective config, its references, and the outcome native validation reaches.
pub(super) struct ValidateTestCase {
    pub(super) description: &'static str,
    pub(super) config: Vec<(&'static str, Value)>,
    /// `kind:name` per reference.
    pub(super) references: &'static [&'static str],
    pub(super) query_sql: &'static str,
    /// `accepted`, `deferred`, or the exact error message.
    pub(super) expected_outcome: &'static str,
}

/// One header `time_travel_retention` value and the override Python resolves.
pub(super) struct RetentionOverrideTestCase {
    pub(super) description: &'static str,
    pub(super) value: Option<Value>,
    pub(super) expected_override: Result<RetentionOverride, ValidationStop>,
}

/// One header `table_type` value and the override Python resolves.
pub(super) struct TableTypeOverrideTestCase {
    pub(super) description: &'static str,
    pub(super) value: Option<Value>,
    pub(super) expected_override: Result<TableTypeOverride, ValidationStop>,
}

/// One model's column renames and the first error validation reports, if any.
pub(super) struct ColumnMigrationTestCase {
    pub(super) description: &'static str,
    pub(super) materialized: Option<&'static str>,
    pub(super) model_migrates: bool,
    /// `(column, migrate_from)` per column.
    pub(super) columns: &'static [(&'static str, Option<&'static str>)],
    pub(super) expected_message: Option<&'static str>,
}

/// One configured target: its name, the file defining it, and `(sink, enabled, file deciding it)` per sink.
pub(super) type ConfiguredSinkTarget = (
    &'static str,
    &'static str,
    &'static [(&'static str, bool, &'static str)],
);

/// One model's effective config, the sinks each target configures, and the outcome.
pub(super) struct SinkValidateTestCase {
    pub(super) description: &'static str,
    pub(super) config: Vec<(&'static str, Value)>,
    /// `(target, file defining it, [(sink, enabled, file deciding it)])` per configured target.
    pub(super) targets: &'static [ConfiguredSinkTarget],
    /// `accepted`, or the exact error message.
    pub(super) expected_outcome: &'static str,
}

/// A model's `sinks` value and the entries read from it.
pub(super) struct SinkEntriesTestCase {
    pub(super) description: &'static str,
    pub(super) sinks: Value,
    pub(super) expected_entries: Vec<ModelSinkEntry>,
}
