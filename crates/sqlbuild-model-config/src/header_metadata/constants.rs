//! Authored MODEL header metadata keys the native parser recognises.

/// Keys one MODEL column mapping may declare.
pub const MODEL_COLUMN_KEYS: [&str; 7] = [
    "type",
    "nullable",
    "description",
    "audits",
    "migrate_from",
    "key",
    "references",
];
/// The column key that marks a single-column primary key, and its only value.
pub const KEY_COLUMN_KEY: &str = "key";
pub const PRIMARY_KEY_VALUE: &str = "primary";
/// The column key declaring a single-column foreign key, and its two arguments.
pub const REFERENCES_COLUMN_KEY: &str = "references";
pub const REFERENCES_TARGET_ARGUMENT: &str = "to";
pub const REFERENCES_FIELD_ARGUMENT: &str = "field";
/// The calls a foreign key's `to` may name: a model, source or seed in the project.
pub const KEY_TARGET_CALLS: [&str; 3] = ["__ref(", "__source(", "__seed("];
/// The model- or schema-level block of composite keys, and the entries it and each foreign key take.
pub const KEYS_KEY: &str = "keys";
pub const KEYS_PRIMARY_ENTRY: &str = "primary";
pub const KEYS_FOREIGN_ENTRY: &str = "foreign";
pub const FOREIGN_COLUMNS_ENTRY: &str = "columns";
pub const FOREIGN_FIELDS_ENTRY: &str = "fields";
/// The shape each `keys (foreign [...])` entry must have.
pub const FOREIGN_SHAPE: &str = "must be a list of (columns [...], to __ref(\"...\"), fields [...]) naming a model, source or seed";
/// The column key a MODEL header may declare and a SCHEMA declaration may not.
pub const MIGRATE_FROM_KEY: &str = "migrate_from";
/// The column keys only a MODEL header's own columns may set.
pub const MODEL_HEADER_COLUMN_KEYS: [&str; 3] =
    [MIGRATE_FROM_KEY, KEY_COLUMN_KEY, REFERENCES_COLUMN_KEY];
/// Audit options that are not passed to the audit as arguments.
pub const AUDIT_OPTION_KEYS: [&str; 9] = [
    "name",
    "description",
    "severity",
    "run_scope",
    "always_run",
    "thresholds",
    "minimum_samples",
    "evidence_limit",
    "meta",
];
/// The `thresholds` keys of the warning and error bounds.
pub const THRESHOLD_WARN_KEY: &str = "warn";
pub const THRESHOLD_ERROR_KEY: &str = "error";
/// Threshold operators, as `ThresholdOperator` values.
pub const THRESHOLD_OPERATORS: [&str; 3] = [BELOW_OPERATOR, ABOVE_OPERATOR, "outside"];
pub const BELOW_OPERATOR: &str = "below";
pub const ABOVE_OPERATOR: &str = "above";
/// Audit severities a header may name.
pub const AUDIT_SEVERITIES: [&str; 2] = ["warn", "error"];
/// The audit that contradicts `nullable = true`.
pub const NOT_NULL_AUDIT_NAME: &str = "not_null";
/// The built-in audits a declared key generates, and the severity they run at.
pub const UNIQUE_AUDIT_NAME: &str = "unique";
pub const RELATIONSHIPS_AUDIT_NAME: &str = "relationships";
pub const UNIQUE_COMBINATION_AUDIT_NAME: &str = "unique_combination";
pub const RELATIONSHIPS_COMBINATION_AUDIT_NAME: &str = "relationships_combination";
pub const KEY_AUDIT_SEVERITY: &str = "error";
/// The enum membership audit and its ordered values argument.
pub const ACCEPTED_VALUES_AUDIT: &str = "accepted_values";
pub const ACCEPTED_VALUES_ARGUMENT: &str = "values";
/// The audit collection on a schema column or model.
pub const AUDITS_KEY: &str = "audits";
/// The help every `ResourceIdentityError` shows.
pub const IDENTITY_HELP: &str = "Rename the authored identity and update its references, selectors, \
and integration keys. SQLBuild does not silently normalize resource identities. Double \
underscores remain valid.";
/// The identity suggested when nothing of the authored name remains.
pub const FALLBACK_IDENTITY: &str = "resource_name";
/// The label MODEL header messages name.
pub const MODEL_LABEL: &str = "model";
/// The code of the nullable column that also declares `not_null`.
pub const NULLABLE_NOT_NULL_CODE: &str = "P002";
/// Keys one `dynamic_columns` family may declare.
pub const DYNAMIC_FAMILY_KEYS: [&str; 5] = [
    "pivot_column",
    "value_column",
    "aggregate",
    "type",
    "name_pattern",
];
/// The family keys that must hold non-blank text, in the order they are checked.
pub const DYNAMIC_REQUIRED_KEYS: [&str; 4] = ["pivot_column", "value_column", "aggregate", "type"];
/// The optional regular expression that classifies a family's runtime columns.
pub const DYNAMIC_NAME_PATTERN_KEY: &str = "name_pattern";
