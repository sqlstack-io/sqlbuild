use crate::relation_names::models::RelationName;

pub(super) struct DependencyCallsTestCase {
    pub(super) description: &'static str,
    pub(super) sql: &'static str,
    pub(super) expected_relations: Vec<RelationName>,
}
