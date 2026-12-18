use crate::full_compile::models::{FullCompile, FullCompileReason};

pub(super) struct LineTestCase {
    pub(super) description: &'static str,
    pub(super) full: FullCompile,
    pub(super) edited: Vec<String>,
    pub(super) expected_line: &'static str,
}

pub(super) struct NamedTestCase {
    pub(super) description: &'static str,
    pub(super) names: Vec<&'static str>,
    pub(super) expected_reasons: Vec<Option<FullCompileReason>>,
}
