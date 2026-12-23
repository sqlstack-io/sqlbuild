//! The physical relations whose every column a statement's output takes through a star.

use std::collections::HashSet;

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;

use crate::star_sources::_helpers::stars::query_stars;
use crate::star_sources::models::StarWalk;

/// Each physical relation, by its name as written and once, that a star in `statement`'s output select list selects, through CTEs and derived tables; names resolve as `profile` resolves them.
#[must_use]
pub fn star_relations(statement: &Expression, profile: &'static dyn DialectProfile) -> Vec<String> {
    let mut walk: StarWalk = query_stars(
        statement,
        &[],
        StarWalk {
            profile,
            names: Vec::new(),
            walked: HashSet::new(),
        },
    );
    let mut seen: Vec<String> = Vec::new();
    walk.names.retain(|name| {
        let fresh: bool = !seen.contains(name);
        seen.push(name.clone());
        fresh
    });
    walk.names
}
