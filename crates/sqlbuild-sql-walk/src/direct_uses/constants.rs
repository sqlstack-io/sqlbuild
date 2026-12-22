//! The clause names a direct column use is reported under, and the names the walk tests for.

pub(crate) const JOIN_ON: &str = "join_on";
pub(crate) const JOIN_MATCH_CONDITION: &str = "join_match_condition";
pub(crate) const JOIN_USING: &str = "join_using";
pub(crate) const WHERE: &str = "where";
pub(crate) const GROUP_BY: &str = "group_by";
pub(crate) const HAVING: &str = "having";
pub(crate) const QUALIFY: &str = "qualify";
pub(crate) const ORDER_BY: &str = "order_by";
pub(crate) const WINDOW_PARTITION_BY: &str = "window_partition_by";
pub(crate) const WINDOW_ORDER_BY: &str = "window_order_by";

/// The column name a parser gives a bare `*` select item.
pub(crate) const STAR: &str = "*";
