//! The derived table a FROM or JOIN relation reads.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::queries::models::Subquery;

/// The subquery `relation` reads as a derived table, past its alias and parentheses.
#[must_use]
pub fn derived_subquery(relation: &Expression) -> Option<&Subquery> {
    match relation {
        Expression::Subquery(subquery) => Some(subquery),
        Expression::Alias(alias) => derived_subquery(&alias.this),
        Expression::Paren(paren) => derived_subquery(&paren.this),
        _ => None,
    }
}
