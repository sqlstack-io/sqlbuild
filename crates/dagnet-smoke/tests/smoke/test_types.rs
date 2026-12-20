pub(crate) struct BuildTestCase {
    pub(crate) description: &'static str,
    pub(crate) command: &'static str,
    pub(crate) project: String,
    pub(crate) expected_output: serde_json::Value,
}

pub(crate) struct FailureTestCase {
    pub(crate) description: &'static str,
    pub(crate) project: String,
    pub(crate) expected_error: &'static str,
}

pub(crate) struct PublicationTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_jobs: [&'static str; 2],
}
