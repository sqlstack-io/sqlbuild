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

/// One change SQLLoad plans for a sink's table, and its parts as SQLBuild shows them.
pub(super) struct SinkChangeTestCase {
    pub(super) description: &'static str,
    pub(super) change: sqlload::schema_plan::models::ColumnChange,
    pub(super) expected_change: (&'static str, &'static str, Option<&'static str>),
}
