//! The selector that selects one frozen node back, as a job run selects it.

use std::collections::{BTreeMap, BTreeSet};

use pyo3::exceptions::PyValueError;
use pyo3::prelude::PyResult;
use sqlbuild_analysis::definition_changes::constants::PYTHON_NODE_KINDS;

use crate::job_settings::constants::{
    AUDIT_NODE_KIND, FUNCTION_NODE_KINDS, LOAD_NODE_KIND, SQL_TEST_NODE_KIND,
};

/// A Python node, load or `named` sink by its key, a SQL unit test by `test:`, an audit by `audit:` and its name, any other node by name, so a source also selects its loader.
pub(crate) fn frozen_selector(key: &str, named: &BTreeSet<String>) -> PyResult<String> {
    let (kind, name) = key
        .split_once(':')
        .ok_or_else(|| PyValueError::new_err("frozen run contains an invalid node key"))?;
    Ok(
        if PYTHON_NODE_KINDS.contains(&kind) || kind == LOAD_NODE_KIND || named.contains(key) {
            key.to_owned()
        } else if kind == SQL_TEST_NODE_KIND {
            format!("test:{name}")
        } else if kind == AUDIT_NODE_KIND {
            format!(
                "{AUDIT_NODE_KIND}:{}",
                name.split(':').next().unwrap_or(name)
            )
        } else {
            name.to_owned()
        },
    )
}

/// One selector per frozen key, in key order; a sink the run `named` keeps its `sink:` key, so the replay names it too.
pub(crate) fn frozen_key_selectors(
    keys: &BTreeSet<String>,
    named: &BTreeSet<String>,
) -> PyResult<Vec<String>> {
    keys.iter().map(|key| frozen_selector(key, named)).collect()
}

/// An exclude selector per function `selection`'s nodes call, directly or through other functions, that `selection` leaves out, given each snapshot node's direct upstream keys. A build of the frozen nodes then plans only the functions its run froze and leaves the others to the warehouse, as the job's exclude did; a selection that holds every function it calls excludes nothing.
pub(crate) fn frozen_function_excludes(
    selection: &BTreeSet<String>,
    upstream: &BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let is_function = |key: &&String| {
        key.split_once(':')
            .is_some_and(|(kind, _)| FUNCTION_NODE_KINDS.contains(&kind))
    };
    let mut excludes: BTreeSet<String> = BTreeSet::new();
    let mut seen: BTreeSet<&String> = BTreeSet::new();
    let mut pending: Vec<&String> = selection.iter().collect();
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        for called in upstream.get(key).into_iter().flatten().filter(is_function) {
            if let Some((kind, name)) = called.split_once(':')
                && !selection.contains(called)
            {
                excludes.insert(format!("kind:{kind},{name}"));
            }
            pending.push(called);
        }
    }
    excludes.into_iter().collect()
}
