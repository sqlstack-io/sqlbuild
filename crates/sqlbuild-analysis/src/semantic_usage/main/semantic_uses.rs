//! The columns a model reads outside its select list, clause by clause.

use std::collections::HashSet;

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;
use crate::semantic_usage::_helpers::clauses::query_uses;
use crate::semantic_usage::models::{UsageFact, UsageInput, UsageTable};

/// Each direct use in `sql` of a column of one of `tables`; none when `dialect` has no native parser or `sql` does not parse.
#[must_use]
pub fn semantic_uses(sql: &str, dialect: &str, tables: &[UsageTable]) -> Vec<UsageFact> {
    let AnalysisRoute::Native(module) = analysis_route(Some(dialect)) else {
        return Vec::new();
    };
    let Ok(parsed) = module.parse(sql) else {
        return Vec::new();
    };
    let input = UsageInput { tables, dialect };
    let mut uses: Vec<UsageFact> = Vec::new();
    for statement in &parsed.statements {
        query_uses(statement, &[], input, &mut uses);
    }
    let mut seen: HashSet<(&'static str, String, String, String, Option<usize>)> = HashSet::new();
    uses.retain(|fact| {
        seen.insert((
            fact.context,
            fact.expression.clone(),
            fact.source_name.clone(),
            fact.column.clone(),
            fact.start,
        ))
    });
    uses
}
