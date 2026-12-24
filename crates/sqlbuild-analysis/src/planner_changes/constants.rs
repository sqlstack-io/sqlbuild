//! Planner change-detection constants shared with the Python planner.

/// Fingerprint metadata key of the model config.
pub const CONFIG_METADATA_KEY: &str = "config";
/// Model config key of cursor inputs.
pub const CURSOR_INPUTS_CONFIG_KEY: &str = "cursor_inputs";
/// Metadata a fingerprint row without metadata records.
pub const EMPTY_FINGERPRINT_METADATA_JSON: &str = "{}";
/// The replay policy value that replays nothing.
pub const FORWARD_ONLY_POLICY: &str = "forward";
/// The replay policy value that replays everything.
pub const FULL_POLICY: &str = "full";
/// Prefix of a bounded replay policy.
pub const BOUNDED_POLICY_PREFIX: &str = "bounded-";
/// The dialect whose unquoted column names fold to lower case for comparison.
pub const CASE_FOLDING_DIALECT: &str = "snowflake";
/// The dialect whose listed `Nullable(T)` column is the `T` a model infers or declares.
pub const NULLABLE_WRAPPER_DIALECT: &str = "clickhouse";
/// The dialect that stores a bare text declaration as one of [`STORED_TEXT_BASES`], as its Python adapter does.
pub const STORED_BARE_TEXT_DIALECT: &str = "tsql";
/// The listed text base types a bare text declaration keeps in [`STORED_BARE_TEXT_DIALECT`].
pub const STORED_TEXT_BASES: [&str; 6] = ["char", "nchar", "ntext", "nvarchar", "text", "varchar"];
/// Declared types without a length that the Python adapters call bare text.
pub const BARE_TEXT_DECLARATIONS: [&str; 3] = ["VARCHAR", "STRING", "TEXT"];
/// At most this many rename mappings are tried for one query.
pub const MAX_CANDIDATE_MAPPINGS: usize = 64;
