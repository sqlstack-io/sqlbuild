/// One required table checked against the tables SQLLoad planned, on one warehouse.
pub(super) struct MissingTablesTestCase {
    pub(super) description: &'static str,
    pub(super) warehouse: Option<sqlload::column_types::models::Warehouse>,
    pub(super) required: &'static str,
    pub(super) planned: &'static [&'static str],
    pub(super) expected_missing: bool,
}
