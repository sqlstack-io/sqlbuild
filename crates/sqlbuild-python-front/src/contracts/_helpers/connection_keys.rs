//! The keys a merged connection sets, and the first of them a warehouse connection can't take.

use pyo3::prelude::{PyAnyMethods, PyResult};
use pyo3::types::{PyString, PyStringMethods};
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlbuild_load::connection_keys::main::connection_key_problem::connection_key_problem;
use sqlbuild_load::session_options::main::load_method_problem::load_method_problem;

use crate::contracts::_helpers::effective_config::Pairs;

/// Why an `adapter` connection setting `keys` can't take its `load_method`, else the first key SQLBuild can't read.
pub(crate) fn key_problem(adapter: &str, keys: &[&str]) -> Option<String> {
    load_method_problem(adapter, keys).or_else(|| connection_key_problem(adapter, keys))
}

/// The merged connection's `kind` as text, when it sets one, and every key it sets.
pub(crate) fn kind_and_keys(merged: &Pairs<'_>) -> PyResult<(Option<String>, Vec<String>)> {
    let mut kind: Option<String> = None;
    let mut keys: Vec<String> = Vec::with_capacity(merged.len());
    for (key, value) in merged {
        let key: String = key.text();
        if key == CONNECTION_KIND_KEY {
            kind = Some(match value.cast::<PyString>() {
                Ok(text) => text.to_string_lossy().into_owned(),
                Err(_) => value.repr()?.to_string(),
            });
        }
        keys.push(key);
    }
    Ok((kind, keys))
}
