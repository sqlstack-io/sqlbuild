//! The relations a query level reads and the columns each one has.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::names::models::{Identifier, Star};
use sqlbabel_syntax::expressions::queries::models::{Cte, Select, With};

use crate::semantic_usage::constants::STAR;
use crate::semantic_usage::models::{LevelRelations, QuerySource, UsageInput, VisibleCte};

/// Whether `name` as written names the column or relation SQLBuild lists unquoted as `listed`.
pub(crate) fn names_match(input: UsageInput<'_>, name: &Identifier, listed: &str) -> bool {
    input.profile.same_identifier(
        &resolved_name(input, name),
        &input.profile.resolved_identifier(listed, false),
    )
}

/// Whether `name` as written names the relation or CTE whose resolved name is `resolved`.
pub(crate) fn names_relation(input: UsageInput<'_>, name: &Identifier, resolved: &str) -> bool {
    input
        .profile
        .same_identifier(&resolved_name(input, name), resolved)
}

/// The name `name` resolves to in the model's dialect.
pub(crate) fn resolved_name(input: UsageInput<'_>, name: &Identifier) -> String {
    input.profile.resolved_identifier(&name.name, name.quoted)
}

/// The lookup key of a resolved name: every dialect compares names no looser than by lowercase.
pub(crate) fn name_key(resolved: &str) -> String {
    resolved.to_lowercase()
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
            name: resolved_name(input, &cte.alias),
            columns,
        });
    }
    ctes
}

/// The FROM and JOIN relations of `select` in order, and every join among them, inside join groups too.
pub(crate) fn level_relations(select: &Select) -> LevelRelations<'_> {
    let mut pending: Vec<&Expression> = select
        .from
        .iter()
        .flat_map(|from| &from.expressions)
        .chain(select.joins.iter().map(|join| &join.this))
        .collect();
    pending.reverse();
    let mut level = LevelRelations {
        relations: Vec::new(),
        joins: select.joins.iter().collect(),
    };
    while let Some(relation) = pending.pop() {
        match relation {
            Expression::JoinedTable(group) if group.alias.is_none() => {
                level.joins.extend(&group.joins);
                pending.extend(group.joins.iter().rev().map(|join| &join.this));
                pending.push(&group.left);
            }
            Expression::Paren(paren) => pending.push(&paren.this),
            Expression::Annotated(annotated) => pending.push(&annotated.this),
            _ => level.relations.push(relation),
        }
    }
    level
}

/// The FROM and JOIN relations of `select`, in order.
pub(crate) fn query_sources(
    select: &Select,
    ctes: &[VisibleCte],
    input: UsageInput<'_>,
) -> Vec<QuerySource> {
    level_relations(select)
        .relations
        .into_iter()
        .map(|relation| relation_source(relation, ctes, input))
        .collect()
}

/// The derived tables of `select`'s FROM and JOIN relations, which are query levels of their own.
pub(crate) fn derived_tables(select: &Select) -> Vec<&Expression> {
    level_relations(select)
        .relations
        .into_iter()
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
            let alias: String = resolved_name(input, table.alias.as_ref().unwrap_or(&table.name));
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
                        .find(|cte| names_relation(input, &table.name, &cte.name))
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
                .map(|alias| resolved_name(input, alias))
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
                alias: resolved_name(input, &alias.alias),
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
                    Expression::Star(star) => columns.extend(star_columns(star, &sources, input)?),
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

/// The columns `star` selects from `sources`; `None` when a source's columns are unknown or a pattern picks them.
fn star_columns(
    star: &Star,
    sources: &[QuerySource],
    input: UsageInput<'_>,
) -> Option<Vec<String>> {
    if star.ilike.is_some() {
        return None;
    }
    let picked: Vec<&QuerySource> = sources
        .iter()
        .filter(|source| {
            star.table
                .as_ref()
                .is_none_or(|qualifier| names_relation(input, qualifier, &source.alias))
        })
        .collect();
    if picked.is_empty() {
        return None;
    }
    let mut columns: Vec<String> = Vec::new();
    for source in picked {
        columns.extend(source.columns.clone()?);
    }
    let excluded: &[Identifier] = star.except.as_deref().unwrap_or_default();
    columns.retain(|column| !excluded.iter().any(|name| names_match(input, name, column)));
    for (from, to) in star.rename.iter().flatten() {
        for column in columns
            .iter_mut()
            .filter(|column| names_match(input, from, column))
        {
            column.clone_from(&to.name);
        }
    }
    Some(columns)
}
