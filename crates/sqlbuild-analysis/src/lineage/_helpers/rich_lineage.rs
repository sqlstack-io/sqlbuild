//! Rich column lineage: a model's native analysis over typed resource columns, with each output column's nullability;
//! columns a star expands read as `star` at medium confidence, after the explicit ones and replacing any of the same name.

use std::collections::HashSet;

use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};
use sqlbabel_semantics::lineage::models::{Nullability, SchemaColumn};
use sqlbuild_core::panics::main::catch_compiler_panic::catch_compiler_panic;

use crate::analysis_route::_helpers::analysis::marker_lineage::{lineage_column, marker_lineage};
use crate::analysis_route::main::schema_column::schema_column;
use crate::analysis_route::types::NativeDialect;
use crate::assembly::analysis_session::constants::{NON_NULL_NULLABILITY, NULLABLE_NULLABILITY};
use crate::lineage::constants::STAR_MODIFIERS;
use crate::lineage::models::{
    LineageColumn, LineageConfidence, LineageNullability, LineageTransformKind, RichLineageColumn,
    RichLineageModel, RichLineageOutcome, RichSchemaResource,
};

/// Analyse every model in parallel; the first panic in request order is the request's error.
pub(crate) fn outcomes_in_order<T: Sync>(
    models: &[T],
    analyse: impl Fn(&T) -> RichLineageOutcome + Sync,
) -> Result<Vec<RichLineageOutcome>, String> {
    let outcomes: Vec<Result<RichLineageOutcome, String>> = models
        .par_iter()
        .map(|model| catch_compiler_panic(|| Ok(analyse(model))))
        .collect();
    outcomes.into_iter().collect()
}

/// The model's named output columns with their lineage and nullability, or why the native parser cannot read it.
pub(crate) fn rich_model_lineage(
    dialect: &dyn NativeDialect,
    model: &RichLineageModel,
    schema: &[RichSchemaResource],
) -> RichLineageOutcome {
    let analysed = marker_lineage(
        dialect,
        (&model.query_sql, &model.placeholders),
        |resource_type, name| {
            let resource: &RichSchemaResource = schema.iter().rev().find(|resource| {
                resource.resource_type == resource_type
                    && resource.name == name
                    && !(resource.assigned.is_empty() && resource.defaulted.is_empty())
            })?;
            Some(typed_columns(resource))
        },
    );
    let (sql, native) = match analysed {
        Ok(analysed) => analysed,
        Err(reason) => return RichLineageOutcome::Skipped(reason),
    };
    let mut explicit: Vec<RichLineageColumn> = Vec::new();
    let mut starred: Vec<RichLineageColumn> = Vec::new();
    for (index, row) in native.lineage.iter().enumerate() {
        if row.output_column.is_empty() {
            continue;
        }
        let mut column: LineageColumn = sorted_sources(lineage_column(row));
        let from_star: bool = !column.upstream_columns.is_empty()
            && row
                .expression_range
                .and_then(|(start, end)| sql.get(start..end))
                .is_some_and(is_star_item);
        if from_star {
            column.transform_kind = LineageTransformKind::Star;
            column.confidence = LineageConfidence::Medium;
        }
        let column = RichLineageColumn {
            column,
            nullability: match native
                .columns
                .get(index)
                .map(|fact| fact.nullability.as_str())
            {
                Some(NON_NULL_NULLABILITY) => LineageNullability::NonNull,
                Some(NULLABLE_NULLABILITY) => LineageNullability::Nullable,
                _ => LineageNullability::Unknown,
            },
        };
        if from_star {
            starred.push(column);
        } else {
            explicit.push(column);
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    starred.retain(|column| seen.insert(column.column.output_column.clone()));
    explicit.retain(|column| !seen.contains(&column.column.output_column));
    let has_star: bool = native.has_star || !starred.is_empty();
    explicit.extend(starred);
    RichLineageOutcome::Built {
        columns: explicit,
        has_star,
    }
}

/// Whether a projection item's text is a star, bare or qualified, such as `*`, `o.*`, `"order lines".*` or `* EXCLUDE (id)`: only a star modifier may follow it.
fn is_star_item(text: &str) -> bool {
    text.find('*').is_some_and(|star| {
        let qualifier: &str = text[..star].trim();
        let rest: &str = text[star + 1..].trim_start();
        let word: &str = rest
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .next()
            .unwrap_or_default();
        (qualifier.is_empty() || qualifier.ends_with('.'))
            && (rest.is_empty()
                || STAR_MODIFIERS
                    .iter()
                    .any(|modifier| word.eq_ignore_ascii_case(modifier)))
    })
}

/// `column` with its upstream columns ordered by resource kind, resource and column, as rich lineage has always listed them.
fn sorted_sources(mut column: LineageColumn) -> LineageColumn {
    column.upstream_columns.sort_by(|left, right| {
        (
            left.resource_type.as_str(),
            &left.resource_name,
            &left.column_name,
        )
            .cmp(&(
                right.resource_type.as_str(),
                &right.resource_name,
                &right.column_name,
            ))
    });
    column
}

/// The resource's columns as Python's dict built them: `assigned` in order, a repeat keeping its position and taking the later type, then `defaulted` names not yet present; an empty type is unknown.
fn typed_columns(resource: &RichSchemaResource) -> Vec<SchemaColumn> {
    let mut columns: Vec<(&str, Option<&str>)> = Vec::new();
    for (name, column_type) in &resource.assigned {
        let column_type: Option<&str> = column_type.as_deref().filter(|text| !text.is_empty());
        match columns.iter_mut().find(|(known, _)| known == name) {
            Some(column) => column.1 = column_type,
            None => columns.push((name, column_type)),
        }
    }
    for (name, column_type) in &resource.defaulted {
        if columns.iter().all(|(known, _)| known != name) {
            columns.push((name, column_type.as_deref().filter(|text| !text.is_empty())));
        }
    }
    columns
        .into_iter()
        .map(|(name, column_type)| {
            schema_column(name, column_type.map(str::to_owned), Nullability::Unknown)
        })
        .collect()
}
