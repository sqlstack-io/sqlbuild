//! Fast lineage of a model without facts, read by its dialect's native analysis module.

use sqlbabel_semantics::lineage::models::Nullability;

use crate::analysis_route::main::lineage_column::lineage_column;
use crate::analysis_route::main::marker_lineage::marker_lineage;
use crate::analysis_route::main::schema_column::schema_column;
use crate::analysis_route::types::NativeDialect;
use crate::lineage::models::{FastLineageOutcome, LineageColumn, LineageSchemaResource};

/// `query_sql`'s lineage over `schema`, unnamed outputs named from `inferred_names`, or its gap.
pub fn fast_lineage(
    dialect: &dyn NativeDialect,
    query: (&str, &[(String, String)]),
    schema: &[LineageSchemaResource],
    inferred_names: &[String],
) -> FastLineageOutcome {
    let analysed = marker_lineage(dialect, query, |resource_type, name| {
        let resource: &LineageSchemaResource = schema.iter().find(|resource| {
            resource.resource_type == resource_type
                && resource.name == name
                && !resource.columns.is_empty()
        })?;
        Some(
            resource
                .columns
                .iter()
                .map(|column| schema_column(column, None, Nullability::Unknown))
                .collect(),
        )
    });
    match analysed {
        Ok((_, native)) => FastLineageOutcome::Built {
            columns: native
                .lineage
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let mut column: LineageColumn = lineage_column(row);
                    if let (true, Some(name)) =
                        (column.output_column.is_empty(), inferred_names.get(index))
                    {
                        column.output_column.clone_from(name);
                    }
                    column
                })
                .collect(),
            has_star: native.has_star,
        },
        Err(reason) => FastLineageOutcome::Unparsed(reason),
    }
}
