pub(crate) struct DiffSelectionTestCase {
    pub(crate) description: &'static str,
    pub(crate) select: &'static [&'static str],
    pub(crate) exclude: &'static [&'static str],
    /// The selected resources, sorted, or the error code.
    pub(crate) expected_selection: Result<&'static [usize], &'static str>,
}

#[derive(Debug)]
pub(crate) struct RawQueryLocksTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: &'static str,
    pub(crate) sql: &'static str,
    pub(crate) expected_writes_or_locks: bool,
}
