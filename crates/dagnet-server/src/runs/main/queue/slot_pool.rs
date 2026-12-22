/// The pool name of a slot key.
pub fn slot_pool(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, pool)| pool)
}
