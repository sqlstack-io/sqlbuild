//! What a star projection can select from at one query level.

use std::collections::HashSet;

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;

use crate::star_sources::types::VisibleCte;

/// One relation a query level reads, as a star selects it.
#[derive(Debug)]
pub(crate) enum StarSource<'a> {
    /// A physical relation, by its name as written.
    Physical(&'a str),
    /// A CTE body or derived table, with the CTEs its own levels can read.
    Query(&'a Expression, Vec<VisibleCte<'a>>),
}

/// The walk's dialect, the physical names it has found so far, and the query bodies it has already walked.
#[derive(Debug)]
pub(crate) struct StarWalk {
    pub(crate) profile: &'static dyn DialectProfile,
    pub(crate) names: Vec<String>,
    pub(crate) walked: HashSet<*const Expression>,
}
