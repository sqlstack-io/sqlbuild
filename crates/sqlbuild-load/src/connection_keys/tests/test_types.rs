pub(super) struct ConnectionKeyProblemTestCase {
    pub(super) description: &'static str,
    pub(super) kind: &'static str,
    pub(super) keys: &'static [&'static str],
    pub(super) expected_problem: Option<&'static str>,
}

pub(super) struct SqlloadConnectionTestCase {
    pub(super) description: &'static str,
    pub(super) settings: &'static str,
    /// The connection's kind, or part of SQLLoad's message refusing it.
    pub(super) expected: &'static str,
}

/// A sign-in SQLBuild documents for a warehouse, and whether SQLLoad can read a target through it.
pub(super) struct SignInParityTestCase {
    pub(super) description: &'static str,
    pub(super) settings: &'static str,
    /// `None` when SQLLoad reads through it; otherwise part of SQLLoad's message refusing it.
    pub(super) expected_refusal: Option<&'static str>,
}
