//! The database a DuckDB schema name clashes with.

use crate::assembly::target_checks::models::Catalog;

/// The first of `catalogs` whose name equals `schema` with case ignored, as DuckDB compares them.
#[must_use]
pub fn clashing_catalog<'a>(schema: &str, catalogs: &'a [Catalog]) -> Option<&'a Catalog> {
    let schema: String = schema.to_lowercase();
    catalogs
        .iter()
        .find(|catalog| catalog.name.to_lowercase() == schema)
}
