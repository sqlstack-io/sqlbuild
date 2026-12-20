use crate::header_metadata::models::DeclaredKeys;
use crate::tests::test_types::Value;

/// One model's `semantic` value, keys and snapshot settings, and the declarations they must give.
pub(super) struct SemanticModelTestCase {
    pub(super) description: &'static str,
    pub(super) model: &'static str,
    pub(super) semantic: Value,
    pub(super) keys: DeclaredKeys,
    /// `materialized`, `unique_key`, `valid_from_column` and `valid_to_column`.
    pub(super) snapshot: [Value; 4],
    /// The declarations as `time=...; dims=...; metrics=...; entities=...`, or `message | help`.
    pub(super) expected_summary: &'static str,
}
