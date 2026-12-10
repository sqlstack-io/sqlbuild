//! The user's own query tag text and the limits warehouses put on it.

/// The model and job setting holding the user's own text for every statement's tag.
pub const QUERY_TAG_KEY: &str = "query_tag";
/// The code of a `query_tag` a warehouse would refuse or cut.
pub const QUERY_TAG_ERROR_CODE: &str = "C262";
/// The longest `query_tag`: Databricks' tag value limit, well inside Snowflake's 2,000-character tag.
pub const QUERY_TAG_CHARACTERS: usize = 128;
/// The longest BigQuery label value.
pub const BIGQUERY_LABEL_CHARACTERS: usize = 63;
/// The adapter whose tags are job labels, with their own characters and length.
pub const BIGQUERY_ADAPTER: &str = "bigquery";
