pub(super) struct SessionOptionKeysTestCase {
    pub(super) description: &'static str,
    pub(super) adapter: &'static str,
    pub(super) loads: &'static str,
    pub(super) expected_keys: &'static [&'static str],
}

pub(super) struct SessionOptionsShapeTestCase {
    pub(super) description: &'static str,
    pub(super) expected_unread: &'static [&'static str],
}

pub(super) struct SessionCallsTestCase {
    pub(super) description: &'static str,
    pub(super) adapter: &'static str,
    pub(super) expected_calls: &'static [&'static str],
}

pub(super) struct LoadMethodProblemTestCase {
    pub(super) description: &'static str,
    pub(super) adapter: &'static str,
    pub(super) keys: &'static [&'static str],
    pub(super) expected_problem: Option<&'static str>,
}
