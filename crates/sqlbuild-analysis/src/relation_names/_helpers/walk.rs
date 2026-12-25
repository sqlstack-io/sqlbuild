//! Python's dict walk over each parsed statement: tables, CTE names and temporary tables.

use dagnet_core::text::main::python_casefold::python_casefold;
use serde_json::{Map, Value};
use sqlbabel_syntax::Expression;

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::assembly::analysis_session::constants::DEPENDENCY_FUNCTION_NAMES;
use crate::auditing::main::replace_reference_calls::replace_reference_calls;
use crate::relation_names::constants::{
    CATALOG_KEY, CREATE_TABLE_KEY, CTE_ALIAS_KEY, CTE_LIST_KEY, NAME_KEY, QUALIFIER_SEPARATOR,
    SCHEMA_KEY, TABLE_KEYS, TEMPORARY_KEY,
};
use crate::relation_names::errors::RelationNamesFailure;
use crate::relation_names::models::{ExtractedRelations, RelationName};

/// Python's `extract_relation_names_impl`: None where the dialect's parser cannot read the SQL whole. A dependency call such as `__ref("orders")` names no relation, as a call in `FROM`, which some dialects refuse to parse, reads it as its bare name.
pub(crate) fn extracted_relations(
    sql: &str,
    dialect: Option<&str>,
) -> Result<Option<ExtractedRelations>, RelationNamesFailure> {
    let Some(statements) = parsed_statements(&bare_dependency_calls(sql), dialect) else {
        return Ok(None);
    };
    let mut extracted: ExtractedRelations = ExtractedRelations::default();
    for statement in &statements {
        let tree: Value = serde_json::to_value(statement)
            .map_err(|error| RelationNamesFailure::Internal(error.to_string()))?;
        let nodes: Vec<&Map<String, Value>> = walked(&tree);
        let cte_names: Vec<String> = nodes.iter().flat_map(|node| cte_names(node)).collect();
        extracted
            .temporary
            .extend(nodes.iter().filter_map(|node| temporary_name(node)));
        let relations = nodes.iter().filter_map(|node| table_name(node));
        for relation in relations {
            let unqualified: bool = relation.schema.is_none() && relation.database.is_none();
            if unqualified
                && (cte_names.contains(&str::to_lowercase(&relation.name))
                    || DEPENDENCY_FUNCTION_NAMES.contains(&relation.name.as_str()))
            {
                continue;
            }
            if !extracted.relations.contains(&relation) {
                extracted.relations.push(relation);
            }
        }
    }
    Ok(Some(extracted))
}

/// `sql` with each dependency call, such as `__ref("orders")`, as its bare name `__ref`.
fn bare_dependency_calls(sql: &str) -> String {
    DEPENDENCY_FUNCTION_NAMES
        .iter()
        .fold(sql.to_owned(), |sql, function| {
            replace_reference_calls(&sql, function, |_| {
                Ok::<_, std::convert::Infallible>(Some((*function).to_owned()))
            })
            .unwrap_or_else(|never| match never {})
        })
}

/// Every statement of `sql` when the dialect's SQLBabel parser reads all of it; none for a dialect it has no parser for.
fn parsed_statements(sql: &str, dialect: Option<&str>) -> Option<Vec<Expression>> {
    let AnalysisRoute::Native(module) = analysis_route(dialect) else {
        return None;
    };
    let Ok(parsed) = module.parse(sql) else {
        return None;
    };
    parsed.gaps.is_empty().then_some(parsed.statements)
}

/// Python's `_walk`: every object, popping the last pending value first.
fn walked(tree: &Value) -> Vec<&Map<String, Value>> {
    let mut nodes: Vec<&Map<String, Value>> = Vec::new();
    let mut pending: Vec<&Value> = vec![tree];
    while let Some(current) = pending.pop() {
        match current {
            Value::Object(map) => {
                nodes.push(map);
                pending.extend(map.values());
            }
            Value::Array(items) => pending.extend(items.iter()),
            _ => {}
        }
    }
    nodes
}

/// Python's `_identifier`: the `name` string of an object.
fn identifier(value: Option<&Value>) -> Option<&str> {
    value?.as_object()?.get(NAME_KEY)?.as_str()
}

/// Python's `_table_names` for one node.
fn table_name(node: &Map<String, Value>) -> Option<RelationName> {
    if !TABLE_KEYS.iter().all(|key| node.contains_key(*key)) {
        return None;
    }
    let name: &str = identifier(node.get(NAME_KEY))?;
    let schema: Option<&str> = identifier(node.get(SCHEMA_KEY));
    let database: Option<&str> = identifier(node.get(CATALOG_KEY));
    if schema.is_none() && database.is_none() && name.contains(QUALIFIER_SEPARATOR) {
        let parts: Vec<&str> = name.split(QUALIFIER_SEPARATOR).collect();
        return Some(RelationName {
            name: parts[parts.len() - 1].to_owned(),
            schema: Some(parts[parts.len() - 2].to_owned()),
            database: parts
                .len()
                .checked_sub(3)
                .map(|index| parts[index].to_owned()),
        });
    }
    Some(RelationName {
        name: name.to_owned(),
        schema: schema.map(str::to_owned),
        database: database.map(str::to_owned),
    })
}

/// Python's `_cte_names` for one node, casefolded.
fn cte_names(node: &Map<String, Value>) -> Vec<String> {
    let Some(Value::Array(ctes)) = node.get(CTE_LIST_KEY) else {
        return Vec::new();
    };
    ctes.iter()
        .filter_map(|cte| identifier(cte.as_object()?.get(CTE_ALIAS_KEY)))
        .map(str::to_lowercase)
        .collect()
}

/// Python's `_temporary_table_names` for one node, casefolded.
fn temporary_name(node: &Map<String, Value>) -> Option<String> {
    let create: &Map<String, Value> = node.get(CREATE_TABLE_KEY)?.as_object()?;
    if create.get(TEMPORARY_KEY) != Some(&Value::Bool(true)) {
        return None;
    }
    let table: &Map<String, Value> = create.get(NAME_KEY)?.as_object()?;
    identifier(table.get(NAME_KEY)).map(python_casefold)
}
