//! Python's `isinstance`, truth and ordering over loaded values.

use crate::project::constants::ZERO_FLOAT;
use dagnet_discovery::models::ConfigValue;
use std::cmp::Ordering;

/// `isinstance(value, int)`, which includes booleans.
pub(crate) fn is_int(value: &ConfigValue) -> bool {
    matches!(
        value,
        ConfigValue::Integer(_) | ConfigValue::BigInteger(_) | ConfigValue::Bool(_)
    )
}

/// `value < bound` for a Python integer `value`.
pub(crate) fn int_below(value: &ConfigValue, bound: i64) -> bool {
    match value {
        ConfigValue::Integer(number) => *number < bound,
        ConfigValue::Bool(flag) => i64::from(*flag) < bound,
        ConfigValue::BigInteger(text) => text.starts_with('-'),
        _ => false,
    }
}

/// `bool(value)`.
pub(crate) fn is_truthy(value: &ConfigValue) -> bool {
    match value {
        ConfigValue::Null => false,
        ConfigValue::Bool(flag) => *flag,
        ConfigValue::Integer(number) => *number != 0,
        ConfigValue::Float(number) => *number != ZERO_FLOAT,
        ConfigValue::String(text) => !text.is_empty(),
        ConfigValue::List(items) => !items.is_empty(),
        ConfigValue::Map(entries) => !entries.is_empty(),
        ConfigValue::BigInteger(_)
        | ConfigValue::Date(_)
        | ConfigValue::DateTime(_)
        | ConfigValue::Time(_) => true,
    }
}

/// Compare two non-negative decimal digit strings without leading zeros.
pub(crate) fn compare_naturals(left: &str, right: &str) -> Ordering {
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}
