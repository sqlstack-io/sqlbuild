//! The relations a query level reads and the columns each one has.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::names::models::Identifier;
use sqlbabel_syntax::expressions::queries::models::{Cte, Select, With};

use crate::analysis_route::main::same_unquoted_name::same_unquoted_name;
use crate::semantic_usage::constants::STAR;
use crate::semantic_usage::models::{QuerySource, UsageInput, VisibleCte};

/// Whether `name` as written names the column or relation called `listed`.
pub(crate) fn names_match(input: UsageInput<'_>, name: &Identifier, listed: &str) -> bool {
    if name.quoted {
        name.name == listed
    } else {
        same_unquoted_name(Some(input.dialect), &name.name, listed)
    }
}

/// The CTEs of a WITH clause, or none.
pub(crate) fn defined(with: Option<&With>) -> &[Cte] {
    with.map(|with| with.ctes.as_slice()).unwrap_or_default()
}

/// `visible` and then `defined`, each CTE's columns read against the ones before it.
pub(crate) fn with_ctes(
    defined: &[Cte],
    visible: &[VisibleCte],
    input: UsageInput<'_>,
) -> Vec<VisibleCte> {
    let mut ctes: Vec<VisibleCte> = visible.to_vec();
    for cte in defined {
        let columns: Option<Vec<String>> = if cte.columns.is_empty() {
            output_columns(&cte.this, &ctes, input)
        } else {
            Some(
                cte.columns
                    .iter()
                    .map(|column| column.name.clone())
                    .collect(),
            )
        };
        ctes.push(VisibleCte {
            name: cte.alias.name.clone(),
            columns,
        });
    }
    ctes
}

/// The FROM and JOIN relations of `select`, in order.
pub(crate) fn query_sources(
    select: &Select,
    ctes: &[VisibleCte],
    input: UsageInput<'_>,
) -> Vec<QuerySource> {
    let from = select.from.iter().flat_map(|from| from.expressions.iter());
    let joins = select.joins.iter().map(|join| &join.this);
    from.chain(joins)
        .map(|relation| relation_source(relation, ctes, input))
        .collect()
}

/// The derived tables of `select`'s FROM and JOIN relations, which are query levels of their own.
pub(crate) fn derived_tables(select: &Select) -> Vec<&Expression> {
    let from = select.from.iter().flat_map(|from| from.expressions.iter());
    from.chain(select.joins.iter().map(|join| &join.this))
        .filter_map(derived_query)
        .collect()
}

fn derived_query(relation: &Expression) -> Option<&Expression> {
    match relation {
        Expression::Subquery(subquery) => Some(&subquery.this),
        Expression::Alias(alias) => derived_query(&alias.this),
        Expression::Paren(paren) => derived_query(&paren.this),
        _ => None,
    }
}

fn relation_source(
    relation: &Expression,
    ctes: &[VisibleCte],
    input: UsageInput<'_>,
) -> QuerySource {
    match relation {
        Expression::Table(table) => {
            let alias: String = table
                .alias
                .as_ref()
                .map_or_else(|| table.name.name.clone(), |alias| alias.name.clone());
            let renamed: Option<Vec<String>> = (!table.column_aliases.is_empty()).then(|| {
                table
                    .column_aliases
                    .iter()
                    .map(|column| column.name.clone())
                    .collect()
            });
            let cte: Option<&VisibleCte> = table
                .schema
                .is_none()
                .then(|| {
                    ctes.iter()
                        .rev()
                        .find(|cte| names_match(input, &table.name, &cte.name))
                })
                .flatten();
            if let Some(cte) = cte {
                return QuerySource {
                    alias,
                    physical: None,
                    columns: renamed.or_else(|| cte.columns.clone()),
                };
            }
            let listed: Option<Vec<String>> = input
                .tables
                .iter()
                .find(|listed| listed.name == table.name.name)
                .map(|listed| listed.columns.clone());
            QuerySource {
                alias,
                physical: Some(table.name.name.clone()),
                columns: renamed.or(listed),
            }
        }
        Expression::Subquery(subquery) => QuerySource {
            alias: subquery
                .alias
                .as_ref()
                .map(|alias| alias.name.clone())
                .unwrap_or_default(),
            physical: None,
            columns: if subquery.column_aliases.is_empty() {
                output_columns(&subquery.this, ctes, input)
            } else {
                Some(
                    subquery
                        .column_aliases
                        .iter()
                        .map(|column| column.name.clone())
                        .collect(),
                )
            },
        },
        Expression::Alias(alias) => {
            let inner: QuerySource = relation_source(&alias.this, ctes, input);
            QuerySource {
                alias: alias.alias.name.clone(),
                physical: inner.physical,
                columns: if alias.column_aliases.is_empty() {
                    inner.columns
                } else {
                    Some(
                        alias
                            .column_aliases
                            .iter()
                            .map(|column| column.name.clone())
                            .collect(),
                    )
                },
            }
        }
        Expression::Paren(paren) => relation_source(&paren.this, ctes, input),
        _ => QuerySource {
            alias: String::new(),
            physical: None,
            columns: None,
        },
    }
}

/// The output column names of `query`; `None` when a star or an unnamed item hides some.
pub(crate) fn output_columns(
    query: &Expression,
    ctes: &[VisibleCte],
    input: UsageInput<'_>,
) -> Option<Vec<String>> {
    match query {
        Expression::Select(select) => {
            let ctes: Vec<VisibleCte> = with_ctes(defined(select.with.as_ref()), ctes, input);
            let sources: Vec<QuerySource> = query_sources(select, &ctes, input);
            let mut columns: Vec<String> = Vec::new();
            for item in &select.expressions {
                match item {
                    Expression::Alias(alias) => columns.push(alias.alias.name.clone()),
                    Expression::Column(column) if column.name.name != STAR => {
                        columns.push(column.name.name.clone());
                    }
                    Expression::Star(_) => {
                        for source in &sources {
                            columns.extend(source.columns.clone()?);
                        }
                    }
                    _ => return None,
                }
            }
            Some(columns)
        }
        Expression::Union(union) => output_columns(&union.left, ctes, input),
        Expression::Intersect(intersect) => output_columns(&intersect.left, ctes, input),
        Expression::Except(except) => output_columns(&except.left, ctes, input),
        Expression::Subquery(subquery) => output_columns(&subquery.this, ctes, input),
        Expression::Paren(paren) => output_columns(&paren.this, ctes, input),
        _ => None,
    }
}
