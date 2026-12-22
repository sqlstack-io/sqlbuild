//! Direct semantic uses resolved to SQLBuild resources and authored locations.

use std::collections::{BTreeMap, BTreeSet};

use crate::lineage::_helpers::references::{
    normalized_sql, physical_resource_name, physical_resources,
};
use crate::lineage::constants::USE_CONFIDENCE;
use crate::lineage::models::{DirectSemanticUse, RichSchemaResource};
use crate::semantic_usage::main::semantic_uses::semantic_uses;
use sqlbuild_sql_walk::direct_uses::models::UsageTable;

/// Keep resource precedence and model order identical to the compiler's lineage view.
pub(crate) fn direct_semantic_uses(
    schema: &[RichSchemaResource],
    models: &[(String, String, String)],
    dialect: &str,
) -> Vec<DirectSemanticUse> {
    let tables: Vec<UsageTable> = schema_mapping(schema)
        .into_iter()
        .map(|(name, columns)| UsageTable {
            name,
            columns: columns.into_iter().collect(),
        })
        .collect();
    model_uses(models, dialect, &tables)
}

/// Each resource's known column names, under its physical name.
fn schema_mapping(schema: &[RichSchemaResource]) -> BTreeMap<String, BTreeSet<String>> {
    let mut tables: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for resource in schema {
        let columns: BTreeSet<String> = resource
            .assigned
            .iter()
            .chain(&resource.defaulted)
            .map(|(name, _)| name.clone())
            .collect();
        if !columns.is_empty() {
            tables.insert(
                physical_resource_name(resource.resource_type, &resource.name),
                columns,
            );
        }
    }
    tables
}

fn model_uses(
    models: &[(String, String, String)],
    dialect: &str,
    tables: &[UsageTable],
) -> Vec<DirectSemanticUse> {
    let mut result: Vec<DirectSemanticUse> = Vec::new();
    for (model, query, authored) in models {
        let resources = physical_resources(query);
        for usage in semantic_uses(&normalized_sql(query), dialect, tables) {
            let Some(resource) = resources
                .iter()
                .rev()
                .find(|item| item.physical_name == usage.source_name)
            else {
                continue;
            };
            let fallback = (
                usage.line.map(|line| line as u64),
                usage.column_offset.map(|offset| offset as u64),
            );
            let (line, offset) = authored_position(authored, &usage.column).unwrap_or(fallback);
            result.push(DirectSemanticUse {
                model: model.clone(),
                context: usage.context.to_owned(),
                expression: usage.expression,
                resource_type: resource.resource_type,
                resource_name: resource.resource_name.clone(),
                column: usage.column,
                confidence: USE_CONFIDENCE.to_owned(),
                line,
                offset,
            });
        }
    }
    result
}

fn authored_position(sql: &str, column: &str) -> Option<(Option<u64>, Option<u64>)> {
    let word = |value: char| value.is_ascii_alphanumeric() || value == '_';
    let mut next_allowed = 0;
    let mut matches = sql.char_indices().filter(|(start, _)| {
        if *start < next_allowed
            || !sql[*start..].starts_with(column)
            || sql[..*start].chars().next_back().is_some_and(word)
            || sql[*start + column.len()..]
                .chars()
                .next()
                .is_some_and(word)
        {
            return false;
        }
        next_allowed = *start + column.len();
        true
    });
    let (start, _) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let prefix = &sql[..start];
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() as u64 + 1;
    let offset = prefix
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count() as u64
        + 1;
    Some((Some(line), Some(offset)))
}
