//! The relations one query level reads, join groups opened up.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::queries::models::Select;

use crate::query_levels::models::LevelRelations;

/// The FROM and JOIN relations of `select` in order, and every join among them, inside join groups too.
#[must_use]
pub fn level_relations(select: &Select) -> LevelRelations<'_> {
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
