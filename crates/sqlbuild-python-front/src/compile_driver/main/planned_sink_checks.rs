//! The sinks a plan delivers whose full `replace` drops what their ClickHouse table holds for a column their model no longer has.

use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlbuild_load::model_sinks::main::sink_check_project::sink_check_project;
use sqlbuild_load::model_sinks::models::ModelSinkDeclaration;

use crate::compile_driver::_helpers::load_projects::named_connection;
use crate::compile_driver::_helpers::model_sinks::{SINK_CONNECTION_KEY, SINK_WRITE_STRATEGY_KEY};
use crate::compile_driver::_helpers::sink_deliveries::each_planned_sink;
use crate::compile_driver::constants::{CLICKHOUSE_KIND, REPLACE_STRATEGY};
use crate::compile_driver::models::PlannedSinkCheck;

/// Each sink `plan` delivers on `target` into a ClickHouse connection with `write_strategy = "replace"`, as its plan check reads it.
pub fn planned_sink_checks<'py>(
    discovered: &Bound<'py, PyAny>,
    (project, plan): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    target: &str,
) -> PyResult<Vec<PlannedSinkCheck>> {
    let mut checks: Vec<PlannedSinkCheck> = Vec::new();
    each_planned_sink(
        (discovered, project, plan),
        target,
        || Ok(()),
        |(config, effective_vars, _), (sink, keys, node)| {
            let strategy: Option<&str> = sink
                .settings
                .get(SINK_WRITE_STRATEGY_KEY)
                .and_then(toml::Value::as_str);
            let Some(name) = keys.get(SINK_CONNECTION_KEY).and_then(toml::Value::as_str) else {
                return Ok(());
            };
            if strategy != Some(REPLACE_STRATEGY) {
                return Ok(());
            }
            let connections: toml::Table =
                named_connection(config, effective_vars, (Some(name), Some(target)))?;
            let kind: Option<&str> = connections
                .get(name)
                .and_then(|connection| connection.get(CONNECTION_KIND_KEY))
                .and_then(toml::Value::as_str);
            if kind != Some(CLICKHOUSE_KIND) {
                return Ok(());
            }
            let sink = ModelSinkDeclaration {
                target: target.to_owned(),
                target_keys: keys.clone(),
                ..sink
            };
            checks.push(PlannedSinkCheck {
                node,
                model: sink.model.clone(),
                project: sink_check_project(&connections, &sink),
            });
            Ok(())
        },
    )?;
    Ok(checks)
}
