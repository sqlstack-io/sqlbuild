//! The columns a model reads outside its select list, clause by clause.

use sqlbuild_sql_walk::direct_uses::main::statement_uses::statement_uses;
use sqlbuild_sql_walk::direct_uses::models::{UsageFact, UsageTable};

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// Each direct use in `sql` of a column of one of `tables`; none when `dialect` has no native parser or `sql` does not parse.
#[must_use]
pub fn semantic_uses(sql: &str, dialect: &str, tables: &[UsageTable]) -> Vec<UsageFact> {
    let AnalysisRoute::Native(module) = analysis_route(Some(dialect)) else {
        return Vec::new();
    };
    let Ok(parsed) = module.parse(sql) else {
        return Vec::new();
    };
    statement_uses(&parsed.statements, tables, module.profile())
}
