use crate::lineage_command::models::GroupLineageTarget;

pub(super) struct TargetLineageTestCase {
    pub(super) description: &'static str,
    pub(super) targets: Vec<String>,
    pub(super) output_format: &'static str,
    pub(super) direction: &'static str,
    pub(super) depth: Option<i64>,
    pub(super) expected_stdout: Result<&'static str, &'static str>,
}

pub(super) struct ResolveTargetTestCase {
    pub(super) description: &'static str,
    pub(super) target: &'static str,
    pub(super) expected_name: Result<&'static str, &'static str>,
}

pub(super) struct GroupTargetTestCase {
    pub(super) description: &'static str,
    pub(super) targets: &'static [&'static str],
    pub(super) within: Option<&'static str>,
    pub(super) expected_output: Result<Option<GroupLineageTarget>, &'static str>,
}
