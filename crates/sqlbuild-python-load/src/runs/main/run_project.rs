//! Plan, apply and load a SQLLoad project whose targets write through SQLBuild's sessions.

use std::collections::BTreeMap;

use sqlload::adapters::session::models::SessionConnection;
use sqlload::committed_rows::types::CommittedRows;
use sqlload::loader::main::apply_project::apply_project;
use sqlload::loader::main::connect_targets::connect_targets;
use sqlload::loader::main::load_tables::load_tables;
use sqlload::loader::main::plan_project::plan_project;
use sqlload::loader::models::{LoadRun, PlanOptions};
use sqlload::project::main::parse_python_project::parse_python_project;
use sqlload::python_sources::models::PythonSource;
use std::sync::Arc;

use sqlload::python_sources::types::PythonHost;

use crate::runs::_helpers::stack::on_load_stack;
use crate::runs::_helpers::tables::{
    load_messages, missing_tables, planned_tables, unloaded_tables,
};
use crate::runs::models::{LoadedTable, ProjectRun};

/// Each selected table's load of the project `text` with the `python` sources `host` runs, `committed` hearing the rows it has committed after each commit; nothing loads when the plan lacks a `required` table.
pub fn run_project(
    (text, python, host): (&str, Vec<PythonSource>, Option<Arc<dyn PythonHost>>),
    sessions: BTreeMap<String, SessionConnection>,
    (options, required): (PlanOptions, Vec<String>),
    committed: Option<CommittedRows>,
) -> Result<ProjectRun, String> {
    let warehouse = sessions.values().next().map(|session| session.warehouse);
    let mut project = parse_python_project(text, &|_| None, (&python, sessions))
        .map_err(|error| error.to_string())?;
    project.python_host = host.clone();
    on_load_stack(|| async {
        let destinations = connect_targets(&project)
            .await
            .map_err(|error| error.to_string())?;
        let plan = plan_project(&project, &destinations, &options)
            .await
            .map_err(|error| error.to_string())?;
        if !plan.problems.is_empty() {
            return Err(load_messages(&project, plan.problems.clone()).join("\n"));
        }
        let planned: Vec<String> = planned_tables(&plan);
        let missing: Vec<String> = missing_tables(&required, &planned, warehouse);
        if !missing.is_empty() {
            return Ok(ProjectRun {
                tables: Vec::new(),
                planned,
                missing,
            });
        }
        apply_project(&plan, &destinations)
            .await
            .map_err(|error| error.to_string())?;
        let run = LoadRun {
            project: &project,
            destinations: &destinations,
            host,
            options: &options,
        };
        let mut tables: Vec<LoadedTable> = Vec::new();
        for outcome in load_tables(&run, &plan, None, committed.clone()).await {
            let (loaded, changes, warnings) = match outcome.loaded {
                Ok(loaded) => (Ok(loaded.rows), loaded.changes, loaded.warnings),
                Err(error) => (
                    Err(load_messages(&project, vec![error]).concat()),
                    Vec::new(),
                    Vec::new(),
                ),
            };
            tables.push(LoadedTable {
                table: outcome.table,
                loaded,
                changes,
                warnings,
                retryable: outcome.retryable,
            });
        }
        tables.extend(unloaded_tables(&project, &plan, &tables));
        Ok(ProjectRun {
            tables,
            planned,
            missing,
        })
    })
}
