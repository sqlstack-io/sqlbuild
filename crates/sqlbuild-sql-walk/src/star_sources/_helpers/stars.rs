//! Star projections followed through the CTEs and derived tables they select from.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::names::models::Identifier;
use sqlbabel_syntax::expressions::queries::models::{Select, With};

use crate::query_levels::main::level_relations::level_relations;
use crate::star_sources::constants::STAR;
use crate::star_sources::models::{StarSource, StarWalk};
use crate::star_sources::types::VisibleCte;

/// `walk` with the physical relations the stars of `query`'s output select list take, with `visible` CTEs in scope.
pub(crate) fn query_stars<'a>(
    query: &'a Expression,
    visible: &[VisibleCte<'a>],
    walk: StarWalk,
) -> StarWalk {
    match query {
        Expression::Select(select) => select_stars(select, visible, walk),
        Expression::Union(operation) => set_stars(
            [&operation.left, &operation.right],
            operation.with.as_ref(),
            visible,
            walk,
        ),
        Expression::Intersect(operation) => set_stars(
            [&operation.left, &operation.right],
            operation.with.as_ref(),
            visible,
            walk,
        ),
        Expression::Except(operation) => set_stars(
            [&operation.left, &operation.right],
            operation.with.as_ref(),
            visible,
            walk,
        ),
        Expression::Subquery(subquery) => query_stars(&subquery.this, visible, walk),
        Expression::Paren(paren) => query_stars(&paren.this, visible, walk),
        Expression::Annotated(annotated) => query_stars(&annotated.this, visible, walk),
        _ => walk,
    }
}

/// Both branches of a set operation, whose outputs line up column by column.
fn set_stars<'a>(
    branches: [&'a Expression; 2],
    with: Option<&'a With>,
    visible: &[VisibleCte<'a>],
    walk: StarWalk,
) -> StarWalk {
    let ctes: Vec<VisibleCte<'a>> = with_ctes(with, visible, &walk);
    branches
        .into_iter()
        .fold(walk, |walk, branch| query_stars(branch, &ctes, walk))
}

fn select_stars<'a>(select: &'a Select, visible: &[VisibleCte<'a>], walk: StarWalk) -> StarWalk {
    let mut walk: StarWalk = walk;
    let ctes: Vec<VisibleCte<'a>> = with_ctes(select.with.as_ref(), visible, &walk);
    let sources: Vec<(String, StarSource<'a>)> = level_relations(select)
        .relations
        .into_iter()
        .filter_map(|relation| star_source(relation, &ctes, &walk))
        .collect();
    for projection in &select.expressions {
        let Some(qualifier) = star_qualifier(projection) else {
            continue;
        };
        let qualifier: Option<String> = qualifier.map(|name| resolved(name, &walk));
        for (scope_name, source) in &sources {
            if qualifier
                .as_ref()
                .is_some_and(|qualifier| !walk.profile.same_identifier(qualifier, scope_name))
            {
                continue;
            }
            match source {
                StarSource::Physical(name) => walk.names.push((*name).to_owned()),
                StarSource::Query(body, body_ctes) => {
                    if walk.walked.insert(std::ptr::from_ref(*body)) {
                        walk = query_stars(body, body_ctes, walk);
                    }
                }
            }
        }
    }
    walk
}

/// `visible` and then the CTEs `with` defines, each body reading only the ones before it.
fn with_ctes<'a>(
    with: Option<&'a With>,
    visible: &[VisibleCte<'a>],
    walk: &StarWalk,
) -> Vec<VisibleCte<'a>> {
    let mut ctes: Vec<VisibleCte<'a>> = visible.to_vec();
    for cte in with.map(|with| with.ctes.as_slice()).unwrap_or_default() {
        ctes.push((resolved(&cte.alias, walk), &cte.this));
    }
    ctes
}

/// A FROM or JOIN relation's name in scope and what a star over it selects; `None` for one a star cannot follow.
fn star_source<'a>(
    relation: &'a Expression,
    ctes: &[VisibleCte<'a>],
    walk: &StarWalk,
) -> Option<(String, StarSource<'a>)> {
    match relation {
        Expression::Table(table) => {
            let scope_name: String = resolved(table.alias.as_ref().unwrap_or(&table.name), walk);
            let name: String = resolved(&table.name, walk);
            let cte: Option<usize> = if table.schema.is_none() {
                ctes.iter()
                    .rposition(|(cte, _)| walk.profile.same_identifier(cte, &name))
            } else {
                None
            };
            let source: StarSource<'a> = match cte {
                Some(index) => StarSource::Query(ctes[index].1, ctes[..index].to_vec()),
                None => StarSource::Physical(&table.name.name),
            };
            Some((scope_name, source))
        }
        Expression::Subquery(subquery) => Some((
            subquery
                .alias
                .as_ref()
                .map(|alias| resolved(alias, walk))
                .unwrap_or_default(),
            StarSource::Query(&subquery.this, ctes.to_vec()),
        )),
        _ => None,
    }
}

/// A star projection's qualifier, `Some(None)` for a bare star, or `None` for any other projection.
fn star_qualifier(projection: &Expression) -> Option<Option<&Identifier>> {
    match projection {
        Expression::Star(star) => Some(star.table.as_ref()),
        Expression::Column(column) if column.name.name == STAR && !column.name.quoted => {
            Some(column.table.as_ref())
        }
        _ => None,
    }
}

fn resolved(name: &Identifier, walk: &StarWalk) -> String {
    walk.profile.resolved_identifier(&name.name, name.quoted)
}
