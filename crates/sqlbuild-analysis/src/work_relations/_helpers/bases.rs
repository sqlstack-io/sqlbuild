//! The relation names a name shaped like a build's work relation would be named after.

use crate::work_relations::constants::{
    BATCH_IDENTITY_HEX_DIGITS, DELTA_RELATION_SUFFIX, PREVIOUS_RELATION_PREFIX,
    REBUILD_RELATION_PREFIX, TABLE_TYPE_SWAP_DIGEST_HEX_DIGITS, TABLE_TYPE_SWAP_PREFIX,
    WORK_RELATION_INFIXES, WORK_RELATION_SUFFIXES,
};

/// Every relation name `folded` would be a build's work relation for, by suffix, infix or prefix.
pub(crate) fn work_relation_bases(folded: &str) -> Vec<&str> {
    let suffixed = WORK_RELATION_SUFFIXES
        .iter()
        .filter_map(|suffix| folded.strip_suffix(suffix));
    let infixed = WORK_RELATION_INFIXES
        .iter()
        .filter_map(|infix| before_infix(folded, infix));
    let prefixed = [REBUILD_RELATION_PREFIX, PREVIOUS_RELATION_PREFIX]
        .iter()
        .filter_map(|prefix| folded.strip_prefix(prefix));
    suffixed
        .chain(infixed)
        .chain(prefixed)
        .chain(batch_delta_base(folded))
        .chain(
            folded
                .strip_prefix(TABLE_TYPE_SWAP_PREFIX)
                .and_then(|rest| strip_hex_tail(rest, "__", TABLE_TYPE_SWAP_DIGEST_HEX_DIGITS)),
        )
        .filter(|base| !base.is_empty())
        .collect()
}

/// A concurrent microbatch's delta ends in `__delta_` and the batch's hex identity.
fn batch_delta_base(folded: &str) -> Option<&str> {
    strip_hex_tail(folded, "_", BATCH_IDENTITY_HEX_DIGITS)?.strip_suffix(DELTA_RELATION_SUFFIX)
}

/// `name` without its last `digits` hex digits and the separator before them.
fn strip_hex_tail<'a>(name: &'a str, separator: &str, digits: usize) -> Option<&'a str> {
    let split = name.len().checked_sub(digits)?;
    let (head, tail) = (name.get(..split)?, name.get(split..)?);
    if !tail.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    head.strip_suffix(separator)
}

/// The part of `folded` before the first `infix`.
fn before_infix<'a>(folded: &'a str, infix: &str) -> Option<&'a str> {
    Some(&folded[..folded.find(infix)?])
}
