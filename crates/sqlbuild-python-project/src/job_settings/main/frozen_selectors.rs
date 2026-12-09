//! The selectors that select a frozen run's nodes back, and leave out the functions it did not freeze.

use std::collections::BTreeMap;

use pyo3::prelude::PyResult;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::frozen_selector::{
    frozen_function_excludes, frozen_key_selectors,
};

/// One selector per frozen node the run has not skipped, and, for a build, an exclude selector per function those nodes call that the run did not freeze, given each snapshot node's direct upstream keys.
pub fn frozen_selectors(
    frozen: &RunRequest,
    skipped_nodes: &BTreeMap<String, String>,
    upstream: &BTreeMap<String, Vec<String>>,
) -> PyResult<(Vec<String>, Vec<String>)> {
    let excludes: Vec<String> = match frozen.command {
        RunCommand::Build => frozen_function_excludes(&frozen.selection, upstream),
        _ => Vec::new(),
    };
    Ok((
        frozen_key_selectors(&frozen.selection, skipped_nodes)?,
        excludes,
    ))
}
