//! Reference kinds audit validation reads and the cross-resource audit threshold.

pub(crate) const REF_KIND: &str = "ref";
pub(crate) const SEED_KIND: &str = "seed";
pub(crate) const SOURCE_KIND: &str = "source";
pub(crate) const DBT_REF_KIND: &str = "dbt_ref";
pub(crate) const TABLE_FUNCTION_KIND: &str = "table_fn";
pub(crate) const MODEL_RESOURCE: &str = "model";
pub(crate) const SOURCE_RESOURCE: &str = "source";
pub(crate) const SEED_RESOURCE: &str = "seed";
pub(crate) const FUNCTION_RESOURCE: &str = "function";
pub(crate) const RELATIONSHIPS_AUDIT: &str = "relationships";
pub(crate) const RELATIONSHIPS_TARGET_ARGUMENT: &str = "to";
pub(crate) const UNIQUE_AUDIT: &str = "unique";
/// The key arguments of `unique` and `relationships`: one column or field, or a list of them.
pub(crate) const COLUMN_ARGUMENT: &str = "column";
pub(crate) const COLUMNS_ARGUMENT: &str = "columns";
pub(crate) const FIELD_ARGUMENT: &str = "field";
pub(crate) const FIELDS_ARGUMENT: &str = "fields";
/// The SQL `unique` and `relationships` derive from their key columns.
pub(crate) const COLUMNS_PRESENT_ARGUMENT: &str = "columns_present";
pub(crate) const UNMATCHED_ARGUMENT: &str = "unmatched";
/// The calls that make a `relationships` target a dependency on a built relation.
pub(crate) const RELATION_REFERENCE_CALLS: [&str; 4] =
    ["__ref(", "__source(", "__seed(", "__dbt_ref("];
/// Singular audits reading fewer models must also read a companion resource.
pub(crate) const CROSS_MODEL_MINIMUM: usize = 2;
/// The run scope Python falls back to without an instance or project value.
pub(crate) const FALLBACK_RUN_SCOPE: &str = "delta_and_final";
/// Built-in generic audit names and SQL bodies; a project audit may not reuse a name.
pub const BUILTIN_AUDITS: [(&str, &str); 4] = [
    (
        "accepted_values",
        "SELECT @column\nFROM @relation\nWHERE @column IS NOT NULL\n  AND @column NOT IN (@'values')",
    ),
    (
        "not_null",
        "SELECT @column\nFROM @relation\nWHERE @column IS NULL",
    ),
    (
        "relationships",
        "SELECT @columns\nFROM @relation\nWHERE @columns_present\n  AND @unmatched",
    ),
    (
        "unique",
        "SELECT @columns, COUNT(*) AS duplicate_count\nFROM @relation\nWHERE @columns_present\nGROUP BY @columns\nHAVING COUNT(*) > 1",
    ),
];
