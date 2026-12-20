//! The selectors that select a frozen run's nodes back, and leave out the functions it did not freeze.

use std::collections::BTreeMap;

use pyo3::prelude::PyResult;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::frozen_selector::{frozen_key_selectors, frozen_sinks};
use crate::job_settings::models::FrozenSelection;

/// One selector per frozen node, the build deciding which of them run, a model's sinks coming back with it, and, for a build, the [`FrozenSelection::excludes`], given each snapshot node's direct upstream keys.
pub fn frozen_selectors(
    frozen: &RunRequest,
    upstream: &BTreeMap<String, Vec<String>>,
) -> PyResult<FrozenSelection> {
    let (selection, _) = frozen_sinks(&frozen.selection, &frozen.named_sinks, upstream);
    let exclude: Vec<String> = if frozen.command == RunCommand::Build {
        FrozenSelection::excludes(&frozen.selection, upstream)
    } else {
        Vec::new()
    };
    Ok(FrozenSelection {
        selectors: frozen_key_selectors(&selection)?,
        exclude,
    })
}
