//! The selectors that select a frozen run's nodes back, and leave out the functions it did not freeze.

use std::collections::{BTreeMap, BTreeSet};

use pyo3::prelude::PyResult;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::frozen_selector::{
    frozen_function_excludes, frozen_key_selectors, frozen_sinks,
};
use crate::job_settings::models::FrozenSelection;

/// One selector per frozen node, the build deciding which of them run, a model's sinks coming back with it, and, for a build, the [`frozen_excludes`], given each snapshot node's direct upstream keys.
pub fn frozen_selectors(
    frozen: &RunRequest,
    upstream: &BTreeMap<String, Vec<String>>,
) -> PyResult<FrozenSelection> {
    let (selection, _) = frozen_sinks(&frozen.selection, &frozen.named_sinks, upstream);
    let exclude: Vec<String> = if frozen.command == RunCommand::Build {
        frozen_excludes(&frozen.selection, upstream)
    } else {
        Vec::new()
    };
    Ok(FrozenSelection {
        selectors: frozen_key_selectors(&selection)?,
        exclude,
    })
}

/// The exclude selectors a build of the frozen `selection` takes, as a worker's build and a location's plan of it both do: one per sink of a frozen model the run left out, and one per function those nodes call that the run did not freeze, given each snapshot node's direct upstream keys. Which sinks the run named doesn't change them, since a named sink is one the run selected.
#[must_use]
pub fn frozen_excludes(
    selection: &BTreeSet<String>,
    upstream: &BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    frozen_sinks(selection, &BTreeSet::new(), upstream)
        .1
        .into_iter()
        .chain(frozen_function_excludes(selection, upstream))
        .collect()
}
