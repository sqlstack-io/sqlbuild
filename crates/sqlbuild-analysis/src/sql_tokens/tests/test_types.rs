/// Recorded SQL and its fingerprint, baselined against the current SQL's fingerprint.
pub(super) struct BaselineFingerprintTestCase {
    pub(super) description: &'static str,
    pub(super) current_sql: &'static str,
    pub(super) recorded_definition: &'static str,
    /// The recorded hash, or `None` when it is the current scheme's own hash of the current SQL.
    pub(super) recorded_hash: Option<&'static str>,
    /// Why fingerprinting the recorded definition fails, when it does.
    pub(super) recorded_fingerprint_failure: Option<&'static str>,
    /// Whether the baseline is the recorded hash, and whether it is the current fingerprint.
    pub(super) expected_matches_recorded_and_current: (bool, bool),
}

/// A warehouse dialect, and whether SQLBabel's fingerprints are built with its own tokens.
pub(super) struct DialectFingerprintTestCase {
    pub(super) description: &'static str,
    pub(super) dialect: &'static str,
    pub(super) expected_built_in: bool,
}

/// A word a model may be named, and whether a dialect reserves it.
pub(super) struct ReservedWordTestCase {
    pub(super) description: &'static str,
    /// An adapter's SQL dialect name, as `sql_analysis_dialect_name` gives it.
    pub(super) dialect: &'static str,
    pub(super) word: &'static str,
    pub(super) expected_reserved: bool,
}
