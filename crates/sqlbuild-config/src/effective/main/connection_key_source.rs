//! Which layer of the merged connection sets one key.

use crate::effective::_helpers::entries::lookup;
use crate::effective::models::{ConnectionLayers, ConnectionSource};

/// The layer whose value for `key` the merged connection keeps, as `effective_connection` merges
/// them, and that value; `None` when no layer sets it.
pub fn connection_key_source<'a, K: Eq, V>(
    layers: &'a ConnectionLayers<K, V>,
    key: &K,
) -> Option<(ConnectionSource<&'a K>, &'a V)> {
    if let Some(value) = lookup(&layers.local, key) {
        return Some((ConnectionSource::Local, value));
    }
    if let Some((name, target)) = &layers.target {
        if let Some(value) = lookup(target, key) {
            return Some((ConnectionSource::Target, value));
        }
        if let Some(name) = name {
            if let Some(value) =
                lookup(&layers.local_named, name).and_then(|named| lookup(named, key))
            {
                return Some((ConnectionSource::LocalNamed(name), value));
            }
            if let Some(value) =
                lookup(&layers.project_named, name).and_then(|named| lookup(named, key))
            {
                return Some((ConnectionSource::ProjectNamed(name), value));
            }
        }
    }
    lookup(&layers.project, key).map(|value| (ConnectionSource::Project, value))
}
