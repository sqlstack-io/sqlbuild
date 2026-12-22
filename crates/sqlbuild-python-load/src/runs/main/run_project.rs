//! Plan, apply and load a SQLLoad project whose targets write through SQLBuild's sessions.

use std::collections::{BTreeMap, HashMap};

use sqlload::adapters::session::models::SessionConnection;
use sqlload::committed_rows::types::CommittedRows;
use sqlload::load_cancel::constants::LOAD_CANCELLED;
use sqlload::load_cancel::models::LoadCancel;
use sqlload::loader::main::apply_project::apply_project;
use sqlload::loader::main::connect_targets::connect_targets;
use sqlload::loader::main::load_tables::load_tables;
use sqlload::loader::main::plan_project::plan_project;
use sqlload::loader::models::{LoadRun, PlanOptions};
use sqlload::project::main::parse_python_project::parse_python_project;
use sqlload::python_sources::models::PythonSource;
use std::sync::Arc;

use sqlload::loader::models::TableOutcome;
use sqlload::python_sources::types::PythonHost;
use sqlload::table_done::types::TableDone;

use crate::runs::_helpers::stack::on_load_stack;
use crate::runs::_helpers::tables::{
    cancelled_tables, load_messages, loaded_table, missing_tables, planned_tables,
    required_by_outcome, table_routes, unloaded_tables,
};
use crate::runs::models::{LoadedTable, ProjectRun};
use crate::runs::types::{TableHeard, TableTold};

/// Each selected table's load of the project `text` with the `python` sources `host` runs, `committed` hearing the rows it has committed after each commit and `heard` each table's load as the report records it (as it finishes, or once the load ends for a table that never ran); nothing loads when the plan lacks a `required` table. A plan `options.cancel` stopped, failing as SQLLoad's cancel, leaves each `required` table not started, as cancelled.
pub fn run_project(
    (text, python, host): (&str, Vec<PythonSource>, Option<Arc<dyn PythonHost>>),
    sessions: BTreeMap<String, SessionConnection>,
    (options, required): (PlanOptions, Vec<String>),
    (committed, heard): (Option<CommittedRows>, Option<TableHeard>),
) -> Result<ProjectRun, String> {
    let warehouse = sessions.values().next().map(|session| session.warehouse);
    let mut project = parse_python_project(text, &|_| None, (&python, sessions))
        .map_err(|error| error.to_string())?;
    project.python_host = host.clone();
    on_load_stack(|| async {
        let destinations = connect_targets(&project)
            .await
            .map_err(|error| error.to_string())?;
        let cancelled = || {
            options
                .cancel
                .as_ref()
                .is_some_and(LoadCancel::is_cancelled)
        };
        let plan = match plan_project(&project, &destinations, &options).await {
            Ok(plan) => plan,
            Err(error)
                if cancelled()
                    && error.to_string().contains(LOAD_CANCELLED)
                    && !required.is_empty() =>
            {
                let tables = cancelled_tables(&required);
                if let Some(heard) = &heard {
                    tables
                        .iter()
                        .for_each(|table| heard(table, std::slice::from_ref(&table.table)));
                }
                return Ok(ProjectRun {
                    tables,
                    planned: Vec::new(),
                    missing: Vec::new(),
                });
            }
            Err(error) => return Err(error.to_string()),
        };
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
        let load: Option<String> = project.sources.keys().next().cloned();
        let required_by: Arc<HashMap<String, Vec<String>>> =
            Arc::new(required_by_outcome(&plan, &required, warehouse));
        let routes: Arc<HashMap<String, &'static str>> = Arc::new(table_routes(&plan));
        let tell: Option<TableTold> = heard.map(|heard| {
            let required_by = Arc::clone(&required_by);
            Arc::new(move |table: &LoadedTable| {
                heard(
                    table,
                    required_by.get(&table.table).map_or(&[][..], Vec::as_slice),
                );
            }) as TableTold
        });
        let table_done: Option<TableDone> = tell.clone().map(|tell| -> TableDone {
            let (load, routes) = (load.clone(), Arc::clone(&routes));
            Arc::new(move |outcome: &TableOutcome| {
                tell(&loaded_table(load.as_deref(), &routes, outcome));
            })
        });
        let mut tables: Vec<LoadedTable> =
            load_tables(&run, &plan, None, (committed.clone(), table_done))
                .await
                .iter()
                .map(|outcome| loaded_table(load.as_deref(), &routes, outcome))
                .collect();
        let unloaded: Vec<LoadedTable> = unloaded_tables(&project, &plan, &tables);
        if let Some(tell) = &tell {
            unloaded.iter().for_each(|table| tell(table));
        }
        tables.extend(unloaded);
        Ok(ProjectRun {
            tables,
            planned,
            missing,
        })
    })
}
