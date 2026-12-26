//! The name a double-quoted identifier stores.

/// The text a double-quoted identifier stores, such as `big "orders"` for `"big ""orders"""`; `None` when `name` is not one quoted identifier.
#[must_use]
pub fn stored_quoted_name(name: &str) -> Option<String> {
    name.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .filter(|inner| !inner.is_empty() && !inner.replace("\"\"", "").contains('"'))
        .map(|inner| inner.replace("\"\"", "\""))
}
