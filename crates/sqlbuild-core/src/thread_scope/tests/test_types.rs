pub(super) struct ScopedCallTestCase {
    pub(super) description: &'static str,
    pub(super) held_before: Option<&'static str>,
    pub(super) panics: bool,
    pub(super) expected_held_after: Option<&'static str>,
}

pub(super) struct NestedScopeTestCase {
    pub(super) description: &'static str,
    pub(super) inner_panics: bool,
    pub(super) expected_held: (Option<&'static str>, Option<&'static str>),
}

pub(super) struct DropReadTestCase {
    pub(super) description: &'static str,
    pub(super) expected_held_after: bool,
}
