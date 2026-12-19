pub(super) struct ConnectionKeyProblemTestCase {
    pub(super) description: &'static str,
    pub(super) kind: &'static str,
    pub(super) keys: &'static [&'static str],
    pub(super) expected_problem: Option<&'static str>,
}
