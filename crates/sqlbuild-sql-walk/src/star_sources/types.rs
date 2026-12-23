//! Type aliases of the star walk.

use sqlbabel_syntax::Expression;

/// A CTE a query level can read: its resolved name and body.
pub(crate) type VisibleCte<'a> = (String, &'a Expression);
