use crate::node_failures::models::FailureParts;

pub(super) struct RecordFailureTestCase {
    pub(super) description: &'static str,
    pub(super) parts: FailureParts,
    pub(super) expected_reason: Option<&'static str>,
    pub(super) expected_error_type: Option<&'static str>,
    pub(super) expected_refusal: Option<&'static str>,
}
