//! The selectors that select a frozen run's nodes back, and leave out the functions it did not freeze.

use std::collections::BTreeMap;

use pyo3::prelude::PyResult;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::frozen_selector::{
    frozen_function_excludes, frozen_key_selectors,
};
use crate::job_settings::models::FrozenSelection;

/// One selector per frozen node, the build deciding which of them run, and, for a build, an exclude selector per function those nodes call that the run did not freeze, given each snapshot node's direct upstream keys.
pub fn frozen_selectors(
    frozen: &RunRequest,
    upstream: &BTreeMap<String, Vec<String>>,
) -> PyResult<FrozenSelection> {
    let excludes: Vec<String> = match frozen.command {
        RunCommand::Build => frozen_function_excludes(&frozen.selection, upstream),
        _ => Vec::new(),
    };
    Ok(FrozenSelection {
        selectors: frozen_key_selectors(&frozen.selection, &frozen.named_sinks)?,
        exclude: excludes,
    })
}
