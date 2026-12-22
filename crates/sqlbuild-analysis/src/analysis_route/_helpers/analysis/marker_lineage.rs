//! A model's native analysis with its `ref`, `source` and `seed` calls read as relations of known columns.

use std::collections::HashMap;

use sqlbabel_semantics::lineage::models::SchemaColumn;
use sqlbuild_sqltext::compiler::main::placeholder_defaults::placeholder_defaults;
use sqlbuild_sqltext::sql_scan::main::dialect_lexical_syntax::dialect_lexical_syntax;

use crate::analysis_route::_helpers::analysis::located_gap::{located, unreadable_reason};
use crate::analysis_route::_helpers::analysis::marker_names::{distinct_calls, first_call_names};
use crate::analysis_route::models::{AnalysisInput, NativeAnalysis, ParserGap};
use crate::analysis_route::types::NativeDialect;
use crate::assembly::analysis_session::constants::{
    CONFIDENCE_HIGH, CONFIDENCE_MEDIUM, TRANSFORM_AGGREGATION, TRANSFORM_CAST, TRANSFORM_CONSTANT,
    TRANSFORM_DIRECT, TRANSFORM_STAR,
};
use crate::assembly::analysis_session::models::{LineageRow, SessionFunctions, SessionSchema};
use crate::lineage::models::{
    LineageColumn, LineageConfidence, LineageResourceType, LineageSource, LineageTransformKind,
};
use crate::relation_markers::constants::MARKER_NAME_PREFIX;
use crate::relation_markers::main::markers_as_names::markers_as_names;
use crate::relation_markers::types::MarkerCall;
use crate::semantic_validation::main::normalize_native::normalize_native_sql;

/// The SQL analysed for `query_sql`, which expression ranges index, and its analysis, each referenced resource read with the columns `columns` knows of it; or why the native parser cannot read it.
pub(crate) fn marker_lineage(
    dialect: &dyn NativeDialect,
    (query_sql, placeholders): (&str, &[(String, String)]),
    columns: impl Fn(LineageResourceType, &str) -> Option<Vec<SchemaColumn>>,
) -> Result<(String, NativeAnalysis), String> {
    let (named, calls): (String, Vec<MarkerCall>) =
        markers_as_names(query_sql, &dialect_lexical_syntax(dialect.name()))?;
    let normalised: String = first_call_names(&named, &calls)
        .and_then(|named| normalize_native_sql(&named, dialect.name(), dialect.stub_prefix()))?;
    let sql: String = placeholder_defaults(&normalised, placeholders);
    let referenced: Vec<(String, LineageResourceType, String)> = distinct_calls(&calls)
        .into_iter()
        .filter_map(|(index, (function, name))| {
            let resource_type: LineageResourceType = match function.as_str() {
                "__ref" => LineageResourceType::Model,
                "__source" => LineageResourceType::Source,
                "__seed" => LineageResourceType::Seed,
                _ => return None,
            };
            Some((
                format!("{MARKER_NAME_PREFIX}{index}"),
                resource_type,
                name.clone(),
            ))
        })
        .collect();
    let references: Vec<(String, String, String)> = referenced
        .iter()
        .map(|(marker, resource_type, name)| {
            (
                marker.clone(),
                resource_type.as_str().to_owned(),
                name.clone(),
            )
        })
        .collect();
    let relations: HashMap<String, Vec<SchemaColumn>> = referenced
        .iter()
        .filter_map(|(marker, resource_type, name)| {
            Some((marker.clone(), columns(*resource_type, name)?))
        })
        .collect();
    let schema = SessionSchema {
        relations,
        open: HashMap::new(),
        functions: SessionFunctions::default(),
    };
    let analysis: NativeAnalysis = dialect
        .analyse(&AnalysisInput {
            sql: &sql,
            schema: &schema,
            references: &references,
            extension_functions: &[],
            quoted_ignore_case: false,
        })
        .map_err(|gap: ParserGap| unreadable_reason(dialect.name(), &located(&sql, gap, None)))?;
    Ok((sql, analysis))
}

/// A session lineage row as a lineage column; sources of other resource kinds are dropped.
pub(crate) fn lineage_column(row: &LineageRow) -> LineageColumn {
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
