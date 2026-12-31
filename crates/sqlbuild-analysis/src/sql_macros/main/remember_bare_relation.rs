use sqlbabel_syntax::Expression;

use crate::sql_macros::_helpers::typing::typed_calls;

/// Retain only the position of a bare Snowflake table call, never the syntax tree.
pub(crate) fn remember_bare_relation(sql: &str, analysed: &str, statement: &Expression) {
    typed_calls::remember_bare_relation(sql, analysed, statement);
}
