pub(super) struct WrapTestCase {
    pub(super) description: &'static str,
    pub(super) text: &'static str,
    pub(super) width: usize,
    pub(super) indent: &'static str,
    pub(super) expected_lines: &'static [&'static str],
}
