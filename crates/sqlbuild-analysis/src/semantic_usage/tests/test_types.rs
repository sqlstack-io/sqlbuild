pub(crate) struct SemanticUsesTestCase {
    pub(crate) description: &'static str,
    pub(crate) sql: &'static str,
    /// `(context, expression, relation, column)` of each use, in order.
    pub(crate) expected_uses: &'static [(&'static str, &'static str, &'static str, &'static str)],
}
