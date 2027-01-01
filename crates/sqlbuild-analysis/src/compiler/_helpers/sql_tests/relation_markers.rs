//! Relation marker calls in a serialized pre-order walk of a parsed statement's relations.

use sqlbabel_syntax::expressions::queries::models::{From, Join};
use sqlbabel_syntax::{Expression, ExpressionWalk};

use crate::compiler::constants::DBT_REF_FUNCTION;
use crate::relation_markers::constants::MARKER_NAME_PREFIX;
use crate::relation_markers::types::MarkerCall;

/// Only marker positions are shared; each caller supplies its own reference names.
#[derive(Clone, Debug)]
pub(crate) enum RelationMarker {
    Index(usize),
    Function(MarkerCall),
}

pub(crate) fn relation_markers(expression: &Expression) -> Vec<RelationMarker> {
    expression.dfs().fold(Vec::new(), node_marker_calls)
}

pub(crate) fn bind_markers(markers: &[RelationMarker], named: &[MarkerCall]) -> Vec<MarkerCall> {
    markers
        .iter()
        .filter_map(|marker| match marker {
            RelationMarker::Index(index) => named.get(*index).cloned(),
            RelationMarker::Function(call) => Some(call.clone()),
        })
        .collect()
}

/// FROM then JOIN marker calls of one node, plus the serialized `on` that traversal skips.
fn node_marker_calls(mut calls: Vec<RelationMarker>, node: &Expression) -> Vec<RelationMarker> {
    match node {
        Expression::Select(select) => calls.extend(
            select
                .from
                .iter()
                .flat_map(from_markers)
                .chain(join_markers(&select.joins)),
        ),
        Expression::From(from) => calls.extend(from_markers(from)),
        Expression::Delete(delete) => calls.extend(join_markers(&delete.joins)),
        Expression::JoinedTable(table) => {
            calls.extend(
                marker(&table.left)
                    .into_iter()
                    .chain(join_markers(&table.joins)),
            );
        }
        Expression::Update(update) => calls.extend(
            update
                .from_clause
                .iter()
                .flat_map(from_markers)
                .chain(join_markers(&update.from_joins)),
        ),
        Expression::DataDeletionProperty(property) => {
            return property.on.dfs().fold(calls, node_marker_calls);
        }
        _ => {}
    }
    calls
}

fn from_markers(from: &From) -> impl Iterator<Item = RelationMarker> {
    from.expressions.iter().filter_map(marker)
}

fn join_markers(joins: &[Join]) -> impl Iterator<Item = RelationMarker> {
    joins.iter().filter_map(|join| marker(&join.this))
}

fn marker(expression: &Expression) -> Option<RelationMarker> {
    match expression {
        Expression::Alias(alias) => marker(&alias.this),
        Expression::Function(function) => {
            function_marker(&function.name, &function.args).map(RelationMarker::Function)
        }
        Expression::Table(table) if table.schema.is_none() => table
            .name
            .name
            .strip_prefix(MARKER_NAME_PREFIX)
            .and_then(|index| match index.parse::<usize>() {
                Ok(index) => Some(RelationMarker::Index(index)),
                Err(_) => None,
            }),
        _ => None,
    }
}

fn function_marker(name: &str, args: &[Expression]) -> Option<MarkerCall> {
    let function_name = name.to_ascii_lowercase();
    let referenced_name = if function_name == DBT_REF_FUNCTION {
        match args {
            [Expression::Column(first)] => first.name.name.clone(),
            [Expression::Column(first), Expression::Column(second)] => {
                format!("{}__{}", first.name.name, second.name.name)
            }
            _ => return None,
        }
    } else {
        let [Expression::Column(first)] = args else {
            return None;
        };
        first.name.name.clone()
    };
    Some((function_name, referenced_name))
}
