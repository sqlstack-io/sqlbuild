//! `relevant_sources_sql`: a latest-state read narrowed to the named sources.

use crate::state_tables::main::text_literals::text_literals;

/// `read_sql` filtered to `source_names`, each quoted as a SQL string literal.
pub fn relevant_sources_sql(read_sql: &str, source_names: &[String]) -> String {
    format!(
        "SELECT * FROM ({read_sql}) AS __sqlbuild_relevant WHERE source_name IN ({})",
        text_literals(source_names)
    )
}
