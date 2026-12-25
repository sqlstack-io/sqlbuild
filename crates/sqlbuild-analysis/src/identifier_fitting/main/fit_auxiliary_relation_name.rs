//! Append a suffix to a relation name within an identifier limit.

use crate::identifier_fitting::_helpers::bytes::{short_hash, truncate_bytes};
use sqlbuild_core::identifier_text::main::quote_identifier::quote_identifier;

/// `base_name + suffix`, shortening the base with a stable hash when too long; `Err` carries the message.
///
/// A base written as one double-quoted name, such as `"my orders"`, gets the suffix inside its
/// quotes, so the result names one relation: `"my orders__staging"`.
pub fn fit_auxiliary_relation_name(
    base_name: &str,
    suffix: &str,
    identifier_limit: i64,
) -> Result<String, String> {
    match written_quoted_name(base_name) {
        Some(name) => {
            fit_name(name, suffix, identifier_limit).map(|fitted| quote_identifier(&fitted))
        }
        None => fit_name(base_name, suffix, identifier_limit),
    }
}

/// The text inside `name` when it is one non-empty double-quoted name with no quote inside.
fn written_quoted_name(name: &str) -> Option<&str> {
    name.strip_prefix('"')?
        .strip_suffix('"')
        .filter(|inner| !inner.is_empty() && !inner.contains('"'))
}

fn fit_name(base_name: &str, suffix: &str, identifier_limit: i64) -> Result<String, String> {
    let whole: i64 = length(base_name) + length(suffix);
    if whole <= identifier_limit {
        return Ok(format!("{base_name}{suffix}"));
    }
    let hash_part: String = format!("_{}", short_hash(base_name));
    let kept_length: i64 = identifier_limit - length(suffix) - length(&hash_part);
    if kept_length < 1 {
        return Err(format!(
            "auxiliary relation suffix '{suffix}' for '{base_name}' cannot fit within identifier limit {identifier_limit}"
        ));
    }
    let kept: usize = usize::try_from(kept_length).unwrap_or(0);
    Ok(format!(
        "{}{hash_part}{suffix}",
        truncate_bytes(base_name, kept)
    ))
}

fn length(value: &str) -> i64 {
    i64::try_from(value.len()).unwrap_or(i64::MAX)
}
