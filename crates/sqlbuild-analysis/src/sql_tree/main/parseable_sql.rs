//! `parseable_sql`: code a dialect's parser can read, with the map of its positions back to the code.

use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;

use crate::relation_markers::main::located_markers_as_names::located_markers_as_names;
use crate::sql_tree::_helpers::source_map::SourceMap;
use crate::sql_tree::_helpers::table_wrapped::table_wrapped;
use crate::sql_tree::constants::SNOWFLAKE_DIALECT;

/// `sql` with each relation marker call as a plain name, and on Snowflake each table function call in `TABLE( )`; an error when its markers can't be read.
pub(crate) fn parseable_sql<'a>(
    sql: &'a str,
    dialect: &str,
    syntax: &LexicalSyntax,
) -> Result<(String, SourceMap<'a>), String> {
    let (named, calls, ranges) = located_markers_as_names(sql, syntax)?;
    let (wrapped, wrappers) = if dialect == SNOWFLAKE_DIALECT {
        let (wrapped, wrappers) = table_wrapped(&named, &calls, syntax);
        (Some(wrapped), wrappers)
    } else {
        (None, Vec::new())
    };
    let map = SourceMap::new(sql, &named, &ranges, wrappers);
    Ok((wrapped.unwrap_or(named), map))
}
