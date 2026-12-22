//! A session lineage row as a lineage column; sources of other resource kinds are dropped.

use crate::assembly::analysis_session::constants::{
    CONFIDENCE_HIGH, CONFIDENCE_MEDIUM, TRANSFORM_AGGREGATION, TRANSFORM_CAST, TRANSFORM_CONSTANT,
    TRANSFORM_DIRECT, TRANSFORM_STAR,
};
use crate::assembly::analysis_session::models::LineageRow;
use crate::lineage::models::{
    LineageColumn, LineageConfidence, LineageResourceType, LineageSource, LineageTransformKind,
};

/// A session lineage row as a lineage column; sources of other resource kinds are dropped.
pub fn lineage_column(row: &LineageRow) -> LineageColumn {
    LineageColumn {
        output_column: row.output_column.clone(),
        transform_kind: match row.transform_code {
            TRANSFORM_DIRECT => LineageTransformKind::Direct,
            TRANSFORM_CAST => LineageTransformKind::Cast,
            TRANSFORM_AGGREGATION => LineageTransformKind::Aggregation,
            TRANSFORM_STAR => LineageTransformKind::Star,
            TRANSFORM_CONSTANT => LineageTransformKind::Constant,
            _ => LineageTransformKind::Expression,
        },
        confidence: match row.confidence_code {
            CONFIDENCE_HIGH => LineageConfidence::High,
            CONFIDENCE_MEDIUM => LineageConfidence::Medium,
            _ => LineageConfidence::Unknown,
        },
        upstream_columns: row
            .sources
            .iter()
            .filter_map(|(resource_type, resource_name, column_name)| {
                Some(LineageSource {
                    resource_type: LineageResourceType::from_value(resource_type)?,
                    resource_name: resource_name.clone(),
                    column_name: column_name.clone(),
                })
            })
            .collect(),
    }
}
