pub(crate) struct SemanticUsesTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static str,
    pub(crate) sql: &'static str,
    /// `(context, expression, relation, column)` of each use, in order.
    pub(crate) expected_uses: &'static [(&'static str, &'static str, &'static str, &'static str)],
}

pub(crate) struct WideUsesTestCase {
    pub(crate) description: &'static str,
    /// Columns in each of the two relations, and unqualified GROUP BY references to them.
    pub(crate) columns: usize,
    pub(crate) expected_uses: usize,
    pub(crate) expected_max_duration: std::time::Duration,
}
