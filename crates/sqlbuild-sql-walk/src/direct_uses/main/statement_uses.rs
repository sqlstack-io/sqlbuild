//! The columns parsed statements read outside their select lists, clause by clause.

use std::collections::HashSet;

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;

use crate::direct_uses::_helpers::clauses::query_uses;
use crate::direct_uses::models::{UsageFact, UsageInput, UsageTable};

/// Each direct use in `statements` of a column of one of `tables`, once, with names resolved as `profile` resolves them.
#[must_use]
pub fn statement_uses(
    statements: &[Expression],
    tables: &[UsageTable],
    profile: &'static dyn DialectProfile,
) -> Vec<UsageFact> {
    let input = UsageInput { tables, profile };
    let mut uses: Vec<UsageFact> = statements
        .iter()
        .flat_map(|statement| query_uses(statement, &[], input))
        .collect();
    let mut seen: HashSet<UsageFact> = HashSet::new();
    uses.retain(|fact| seen.insert(fact.clone()));
    uses
}
