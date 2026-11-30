//! The SQL a local scenario run writes under `target/run/scenarios/<name>/local/`.

use std::path::Path;

use crate::scenario_command::_helpers::paths::{
    function_output_path, model_output_path, safe_file_stem,
};
use crate::scenario_command::_helpers::statements::{
    expectation_artifacts, statements_artifact, statements_text,
};
use crate::scenario_command::constants::FIXTURES_DIR;
use crate::scenario_command::models::{LocalRuntimeInputs, RuntimeArtifact};

/// Converted fixtures, created functions, model SQL, then expectations.
#[must_use]
pub fn build_local_runtime_artifacts(inputs: &LocalRuntimeInputs) -> Vec<RuntimeArtifact> {
    let mut artifacts: Vec<RuntimeArtifact> = inputs
        .fixtures
        .iter()
        .filter_map(|fixture| {
            statements_artifact(
                &Path::new(FIXTURES_DIR).join(format!(
                    "{}__{}.sql",
                    fixture.kind,
                    safe_file_stem(&fixture.logical_name)
                )),
                &fixture.statements,
            )
        })
        .collect();
    for function in &inputs.functions {
        artifacts.push(RuntimeArtifact {
            relative_path: function_output_path(&function.relative_path, &function.language),
            sql: statements_text(&function.statements),
        });
    }
    for (relative_path, sql) in &inputs.models {
        artifacts.push(RuntimeArtifact {
            relative_path: model_output_path(relative_path),
            sql: sql.clone(),
        });
    }
    artifacts.extend(expectation_artifacts(&inputs.expectations));
    artifacts
}
