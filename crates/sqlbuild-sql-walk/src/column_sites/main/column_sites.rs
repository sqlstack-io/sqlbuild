//! Every use of one relation column in parsed statements.

use sqlbabel_semantics::dialects::types::DialectProfile;
use sqlbabel_syntax::Expression;

use crate::column_sites::_helpers::walk::ColumnWalk;
use crate::column_sites::models::{ColumnSites, ColumnTarget};

/// The sites in `statements` that use `target`'s column, with names compared as `profile` resolves them.
#[must_use]
pub fn column_sites(
    statements: &[Expression],
    target: &ColumnTarget<'_>,
    profile: &'static dyn DialectProfile,
) -> ColumnSites {
    ColumnWalk::new(statements, target, profile).sites()
}
