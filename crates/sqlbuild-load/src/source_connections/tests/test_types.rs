pub(super) struct SourceConnectionsTestCase {
    pub(super) description: &'static str,
    pub(super) toml: &'static str,
    pub(super) expected_result: Result<&'static [(&'static str, &'static str)], &'static str>,
}

pub(super) struct TemplatedConnectionTestCase {
    pub(super) description: &'static str,
    pub(super) toml: &'static str,
    pub(super) templated: &'static [(&'static str, bool)],
    pub(super) expected_result: Result<&'static [&'static str], &'static str>,
}
