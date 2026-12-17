//! Dollar-quoted literal boundaries.

use crate::sql_scan::_helpers::dollar;
use crate::sql_scan::models::Unclosed;

/// Return the end of the `$$` or `$tag$` literal opening at `start`, if one opens there.
pub fn dollar_quote_end(sql: &[u8], start: usize) -> Result<Option<usize>, Unclosed> {
    dollar::dollar_quote_end(sql, start)
}
