//! The selectors that select a frozen run's nodes back, and leave out the functions it did not freeze.

use std::collections::BTreeMap;

use pyo3::prelude::PyResult;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::frozen_selector::{
    frozen_function_excludes, frozen_key_selectors, frozen_sinks,
};
use crate::job_settings::models::FrozenSelection;

/// One selector per frozen node, the build deciding which of them run, a model's sinks coming back with it, and, for a build, an exclude selector per sink of a frozen model the run left out and per function those nodes call that the run did not freeze, given each snapshot node's direct upstream keys.
pub fn frozen_selectors(
    frozen: &RunRequest,
    upstream: &BTreeMap<String, Vec<String>>,
) -> PyResult<FrozenSelection> {
    let (selection, sink_excludes) = frozen_sinks(&frozen.selection, &frozen.named_sinks, upstream);
    let exclude: Vec<String> = if frozen.command == RunCommand::Build {
        sink_excludes
            .into_iter()
            .chain(frozen_function_excludes(&frozen.selection, upstream))
            .collect()
    } else {
        Vec::new()
    };
    Ok(FrozenSelection {
        selectors: frozen_key_selectors(&selection)?,
        exclude,
    })
}
