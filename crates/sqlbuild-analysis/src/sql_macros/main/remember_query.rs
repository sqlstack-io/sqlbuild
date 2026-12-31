use sqlbabel_syntax::Expression;

use crate::sql_macros::_helpers::typing::typed_calls;

/// Keep the Snowflake syntax facts the macro passes need, never the syntax tree.
pub(crate) fn remember_query(sql: &str, analysed: &str, statement: &Expression) {
    typed_calls::remember_with_list(analysed, statement);
    typed_calls::remember_bare_relation(sql, analysed, statement);
}
