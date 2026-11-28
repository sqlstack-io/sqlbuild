//! `scoped_statements`: the statements view's rows for some invocations, without reading the rest.

use crate::schema::_helpers::relational_views::statements;

/// The `statements` view's query over only the `recall_events` rows `within` selects, such as one run's.
#[must_use]
pub fn scoped_statements(postgres: bool, within: &str) -> String {
    statements(postgres, Some(within))
}
