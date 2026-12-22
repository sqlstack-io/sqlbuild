/// Bytes a reader no longer takes and what Python's stdout buffer makes of them.
pub(super) struct LostStdoutTestCase {
    pub(super) description: &'static str,
    pub(super) total: usize,
    pub(super) expected_lost: crate::terminal::models::LostStdout,
}

pub(super) struct LineResetTestCase {
    pub(super) description: &'static str,
    pub(super) shared: bool,
    pub(super) terminal: bool,
    pub(super) expected_reset: &'static [u8],
}
