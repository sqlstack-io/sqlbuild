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
