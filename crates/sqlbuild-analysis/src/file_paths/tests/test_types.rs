use std::time::Duration;

/// SQL anchored under a project root, and the SQL DuckDB then runs.
pub(super) struct AnchorTestCase {
    pub(super) description: &'static str,
    pub(super) sql: &'static str,
    pub(super) root: &'static str,
    pub(super) expected_sql: &'static str,
}

/// A file path written so the root can't be put in front of it, the text P030 points at, and whether anchoring rewrites the SQL.
pub(super) struct RefusalTestCase {
    pub(super) description: &'static str,
    pub(super) sql: &'static str,
    pub(super) expected_refused: Option<&'static str>,
    pub(super) expected_rewritten: bool,
}

/// SQL in one dialect, and how many file path sites it has there.
pub(super) struct DialectSitesTestCase {
    pub(super) description: &'static str,
    pub(super) dialect: &'static str,
    pub(super) sql: &'static str,
    pub(super) expected_sites: usize,
}

/// Statements anchored together, the paths written under the root, and the time they may take.
pub(super) struct AnchorWorkTestCase {
    pub(super) description: &'static str,
    pub(super) statements: Vec<String>,
    pub(super) expected_anchored_paths: usize,
    pub(super) expected_at_most: Duration,
}

/// One statement shape grown to `depth` nested calls, and how much longer four times the depth may take.
pub(super) struct AnchorScalingTestCase {
    pub(super) description: &'static str,
    pub(super) function: &'static str,
    pub(super) depth: usize,
    pub(super) expected_at_most_ratio: f64,
}
