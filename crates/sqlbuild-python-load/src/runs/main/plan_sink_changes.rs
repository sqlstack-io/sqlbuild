//! What a full `replace` sink changes in its existing table for the columns its model dropped, from SQLLoad's plan of it from the model's column names.

use std::collections::BTreeMap;

use sqlload::adapters::session::models::SessionConnection;
use sqlload::loader::main::connect_targets::connect_targets;
use sqlload::loader::main::plan_project::plan_project;
use sqlload::loader::models::PlanOptions;
use sqlload::project::main::parse_python_project::parse_python_project;

use crate::runs::_helpers::stack::on_load_stack;
use crate::runs::_helpers::tables::sink_changes;
use crate::runs::models::SinkChanges;

/// The changes SQLLoad plans for the sink project `text` through `sessions`, none of which opens, when its model has the columns `names`: it connects to the sink's destination only; else why it couldn't check, such as that destination being unreachable.
pub fn plan_sink_changes(
    text: &str,
    sessions: BTreeMap<String, SessionConnection>,
    names: Vec<String>,
) -> Result<SinkChanges, String> {
    let project = parse_python_project(text, &|_| None, (&[], sessions))
        .map_err(|error| error.to_string())?;
    let options = PlanOptions {
        plan_only: true,
        session_columns: Some(names),
        ..PlanOptions::default()
    };
    on_load_stack(|| async {
        let destinations = connect_targets(&project)
            .await
            .map_err(|error| error.to_string())?;
        let plan = plan_project(&project, &destinations, &options)
            .await
            .map_err(|error| error.to_string())?;
        sink_changes(&plan)
    })
}
