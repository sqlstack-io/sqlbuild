//! The arguments of one latest-fingerprint read.

/// One latest-fingerprint read of the fingerprint table in one schema.
#[derive(Debug)]
pub struct LatestFingerprintRead {
    pub database: Option<String>,
    pub schema: String,
    pub table_exists: bool,
    /// Whether a missing table is an error instead of an empty set.
    pub require_table: bool,
    /// Node names to keep, or every node when `None`.
    pub node_names: Option<Vec<String>>,
    /// Node types the name filter applies to; other types are kept whole.
    pub filtered_node_types: Vec<String>,
}
