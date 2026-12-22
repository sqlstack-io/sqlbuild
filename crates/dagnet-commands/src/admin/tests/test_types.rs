/// One admin result and what it prints without `--json`.
pub(crate) struct AdminTextTestCase {
    pub(crate) description: &'static str,
    pub(crate) done: crate::admin::models::AdminDone<()>,
    pub(crate) expected_line: Option<&'static str>,
    pub(crate) expected_stdout: &'static str,
}
