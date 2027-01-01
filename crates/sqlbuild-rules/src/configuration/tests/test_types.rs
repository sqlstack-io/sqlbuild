pub(crate) struct RulesConfigTestCase {
    pub(crate) description: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) expected_exception_rules: &'static [&'static str],
}

pub(crate) struct RulesConfigFailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) expected_message: &'static str,
}
