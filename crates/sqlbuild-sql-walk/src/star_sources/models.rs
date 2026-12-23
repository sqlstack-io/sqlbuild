//! What a star projection can select from at one query level.

use std::collections::HashSet;

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;

/// A CTE a query level can read: its resolved name and body.
pub(crate) type VisibleCte<'a> = (String, &'a Expression);

/// One relation a query level reads, as a star selects it.
pub(crate) enum StarSource<'a> {
    /// A physical relation, by its name as written.
    Physical(&'a str),
    /// A CTE body or derived table, with the CTEs its own levels can read.
    Query(&'a Expression, Vec<VisibleCte<'a>>),
}

/// The walk's dialect, the physical names it has found so far, and the query bodies it has already walked.
pub(crate) struct StarWalk {
    pub(crate) profile: &'static dyn DialectProfile,
    pub(crate) names: Vec<String>,
    pub(crate) walked: HashSet<*const Expression>,
}
