//! `scoped_statements`: the statements view's rows for some invocations, without reading the rest.

use crate::schema::_helpers::relational_views::statements;

/// The `statements` view's query over only the `recall_events` rows that `within` selects, such as one run's
/// invocations. The view itself numbers every statement in the store before an outer filter applies, so a
/// read scoped to one run selects from this instead. Each statement's events share its invocation, so the
/// rows are those the view gives for the same invocations.
#[must_use]
pub fn scoped_statements(postgres: bool, within: &str) -> String {
    statements(postgres, Some(within))
}
