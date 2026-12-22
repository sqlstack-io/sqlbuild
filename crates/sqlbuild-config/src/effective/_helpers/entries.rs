//! Python `dict.update` over ordered entries.

/// `mapping.get(key)`.
pub(crate) fn lookup<'a, K: Eq, V>(entries: &'a [(K, V)], key: &K) -> Option<&'a V> {
    entries
        .iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, value)| value)
}
