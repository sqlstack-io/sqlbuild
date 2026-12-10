/// One `query_tag` text on an adapter and whether it is refused.
pub(super) struct QueryTagProblemTestCase {
    pub(super) description: &'static str,
    pub(super) text: String,
    pub(super) adapter: Option<&'static str>,
    pub(super) expected_problem: bool,
}
