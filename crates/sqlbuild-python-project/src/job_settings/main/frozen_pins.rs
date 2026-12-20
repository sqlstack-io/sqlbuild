//! The jobs a frozen ad-hoc build pins, as its worker applies them.

use std::collections::{BTreeMap, BTreeSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use serde_json::Value;
use sqlbuild_analysis::job_settings::main::frozen_given_settings::frozen_given_settings;
use sqlbuild_orchestration::runs::models::{RunCommand, RunRequest};

use crate::job_settings::_helpers::pinned_build::pinned_build;
use crate::job_settings::models::PinnedBuild;

/// A build's pinned jobs, given each snapshot node's direct upstream keys, less the `settings` its command line gives, a job's run that pins its job included; `None` for a published job's run or another verb.
pub fn frozen_pins(
    project_dir: &Bound<'_, PyAny>,
    frozen: &RunRequest,
    settings: &BTreeMap<String, Value>,
    upstream: &BTreeMap<String, Vec<String>>,
) -> PyResult<Option<PinnedBuild>> {
    if frozen.command != RunCommand::Build || (frozen.job_key.is_some() && !frozen.person_build()) {
        return Ok(None);
    }
    let directory = (project_dir.extract()?, Some(frozen.target.clone()));
    let given: BTreeSet<String> = frozen_given_settings(settings, &frozen.job_settings);
    let command = frozen.command.as_str();
    pinned_build(
        project_dir.py(),
        (command, directory),
        (&frozen.jobs, given),
        (upstream, &frozen.named_sinks),
    )
    .map(Some)
}
