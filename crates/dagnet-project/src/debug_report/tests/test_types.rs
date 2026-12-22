use crate::debug_report::models::DebugProvider;
pub(super) struct ProviderLinesTestCase {
    pub(super) description: &'static str,
    pub(super) providers: Vec<DebugProvider>,
    pub(super) verbose: bool,
    pub(super) expected_lines: Vec<(&'static str, &'static str, Option<&'static str>)>,
}
