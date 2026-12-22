/// One required table checked against the tables SQLLoad planned, on one warehouse.
pub(super) struct MissingTablesTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: Option<sqlload::column_types::models::Warehouse>,
    pub(super) required: &'static str,
    pub(super) planned: &'static [&'static str],
    pub(super) expected_missing: bool,
}

/// One route SQLLoad plans for a table, and the label SQLBuild shows for it.
pub(super) struct RouteLabelTestCase {
    pub(super) description: &'static str,
    pub(super) steps: Vec<sqlload::routing::models::Step>,
    pub(super) expected_label: Option<&'static str>,
}
