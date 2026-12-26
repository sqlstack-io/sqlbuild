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

/// A model's `alias` in a dialect, and the refusal it gets: its message and help, or none.
pub(super) struct AliasProblemTestCase {
    pub(super) description: &'static str,
    pub(super) dialect: Option<&'static str>,
    pub(super) alias: &'static str,
    pub(super) expected_problem: Option<(&'static str, &'static str)>,
}

/// A model's `alias` in a dialect, and the name it stores as when its quotes are the dialect's own.
pub(super) struct StoredAliasTestCase {
    pub(super) description: &'static str,
    pub(super) dialect: Option<&'static str>,
    pub(super) alias: &'static str,
    pub(super) expected_name: Option<&'static str>,
}

/// A stored model alias in a dialect, and the SQL that names it, when it needs quoting.
pub(super) struct QuotedAliasTestCase {
    pub(super) description: &'static str,
    pub(super) dialect: Option<&'static str>,
    pub(super) name: &'static str,
    pub(super) expected_sql: Option<&'static str>,
}
