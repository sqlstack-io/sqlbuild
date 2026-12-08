//! Cases for recognising work relation names.

/// A listed name, the names listed beside it, and whether it is a work relation.
pub(super) struct WorkRelationNameTestCase {
    pub description: &'static str,
    pub name: &'static str,
    pub listed_beside: &'static [&'static str],
    pub expected_work_relation: bool,
}
