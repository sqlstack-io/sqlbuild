pub(super) struct ScopedCallTestCase {
    pub(super) description: &'static str,
    pub(super) held_before: Option<&'static str>,
    pub(super) panics: bool,
    pub(super) expected_held_after: Option<&'static str>,
}
