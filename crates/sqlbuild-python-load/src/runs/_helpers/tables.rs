//! Which required destination tables a plan leaves out, and the plan lines SQLBuild shows.

use std::collections::HashMap;

use sqlbuild_load::loads::main::load_message::load_message;
use sqlload::adapters::dispatch::main::dialect::sql_adapter::sql_adapter;
use sqlload::column_types::models::Warehouse;
use sqlload::load_cancel::constants::LOAD_CANCELLED;
use sqlload::loader::models::{ProjectPlan, TableOutcome, TablePlan};
use sqlload::project::models::ProjectConfig;
use sqlload::routing::models::{Route, Step};
use sqlload::schema_plan::models::{ColumnChange, TableAction};

use crate::runs::constants::{
    DROP_REFUSAL_PREFIX, IN_PLACE_ROUTE, LOADER_ROUTE, NO_OUTCOME, PLAN_SUMMARY_MARKS,
    SQLLOAD_COMMAND,
};
use crate::runs::models::{LoadedTable, SinkChange, SinkChanges};

/// The destination table of every table `plan` loads or leaves as it is, in plan order.
pub(crate) fn planned_tables(plan: &ProjectPlan) -> Vec<String> {
    plan.tables
        .iter()
        .map(|table| table.spec.destination.table.clone())
        .chain(plan.skipped.iter().map(|skipped| {
            skipped
                .destination
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_owned()
        }))
        .collect()
}

/// Each table `plan` routes, by the name its outcome reports, with how its rows move.
pub(crate) fn table_routes(plan: &ProjectPlan) -> HashMap<String, &'static str> {
    plan.tables
        .iter()
        .filter_map(|table| Some((table.outcome_name(), route_label(table.route.as_ref()?)?)))
        .collect()
}

/// How a files table's rows move on `route`: in place when the destination reads its own files where they lie, else through the loader, which reads them or copies them to the destination's stage; `None` for a table without files, which neither names.
pub(crate) fn route_label(route: &Route) -> Option<&'static str> {
    match (route.steps.first(), route.is_in_place()) {
        (Some(Step::UseFiles(_)), true) => Some(IN_PLACE_ROUTE),
        (Some(Step::UseFiles(_)), false) => Some(LOADER_ROUTE),
        _ => None,
    }
}

/// `outcome` as SQLBuild records it, with its route from `routes`, its error naming the project's `load` as SQLBuild's `load:` does.
pub(crate) fn loaded_table(
    load: Option<&str>,
    routes: &HashMap<String, &'static str>,
    outcome: &TableOutcome,
) -> LoadedTable {
    let (loaded, changes, warnings) = match &outcome.loaded {
        Ok(loaded) => (
            Ok(loaded.rows),
            loaded.changes.clone(),
            loaded.warnings.clone(),
        ),
        Err(error) => (
            Err(load.map_or_else(|| error.clone(), |load| load_message(load, error))),
            Vec::new(),
            Vec::new(),
        ),
    };
    LoadedTable {
        table: outcome.table.clone(),
        loaded,
        changes,
        warnings,
        retryable: outcome.retryable,
        route: routes.get(&outcome.table).copied(),
    }
}

/// Each `required` table, once, as not started, for a run whose plan the build's cancel stopped, so its tables read as cancelled, as those a cancel keeps from starting after the plan do.
pub(crate) fn cancelled_tables(required: &[String]) -> Vec<LoadedTable> {
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    required
        .iter()
        .filter(|table| seen.insert(table.as_str()))
        .map(|table| LoadedTable {
            table: table.clone(),
            loaded: Err(format!("not started: {LOAD_CANCELLED}")),
            changes: Vec::new(),
            warnings: Vec::new(),
            retryable: false,
            route: None,
        })
        .collect()
}

/// A failure for each table `plan` loads that `loaded` holds no outcome for: a blocked table with why SQLLoad blocked it and the flag that allows it, if any, so a load that never ran is never a success.
pub(crate) fn unloaded_tables(
    project: &ProjectConfig,
    plan: &ProjectPlan,
    loaded: &[LoadedTable],
) -> Vec<LoadedTable> {
    plan.tables
        .iter()
        .filter(|table| !has_outcome(loaded, table))
        .map(|table| {
            let reasons: Vec<String> = match &table.schema.blocked {
                Some(blocked) => vec![blocked.message()],
                None => vec![NO_OUTCOME.to_owned()],
            };
            LoadedTable {
                table: table.outcome_name(),
                loaded: Err(format!(
                    "{}: {}",
                    table.outcome_name(),
                    load_messages(project, reasons).join("; ")
                )),
                changes: Vec::new(),
                warnings: Vec::new(),
                retryable: false,
                route: None,
            }
        })
        .collect()
}

fn has_outcome(loaded: &[LoadedTable], table: &TablePlan) -> bool {
    let name: String = table.outcome_name();
    loaded.iter().any(|done| done.table == name)
}

/// The names in `required` that no table in `planned` is, in `required`'s order: matched as `warehouse` resolves names to objects (see [`same_table`]), so a source reading `RAW_SCORES` reads the `raw_scores` SQLLoad plans on Snowflake. A table SQLLoad finds in two spellings differing only in case is already its plan's problem, naming both.
pub(crate) fn missing_tables(
    required: &[String],
    planned: &[String],
    warehouse: Option<Warehouse>,
) -> Vec<String> {
    required
        .iter()
        .filter(|table| !is_planned(planned, warehouse, table))
        .cloned()
        .collect()
}

/// The names in `required` each table `plan` loads is, by the name its outcome is reported under, matched as [`missing_tables`] matches them.
pub(crate) fn required_by_outcome(
    plan: &ProjectPlan,
    required: &[String],
    warehouse: Option<Warehouse>,
) -> HashMap<String, Vec<String>> {
    plan.tables
        .iter()
        .map(|table| {
            let names: Vec<String> =
                required_names(required, warehouse, &table.spec.destination.table);
            (table.outcome_name(), names)
        })
        .collect()
}

/// The names in `required` that are `table` on `warehouse` (see [`same_table`]).
fn required_names(required: &[String], warehouse: Option<Warehouse>, table: &str) -> Vec<String> {
    required
        .iter()
        .filter(|name| same_table(warehouse, name, table))
        .cloned()
        .collect()
}

/// Whether a table of `planned` is `table` on `warehouse` (see [`same_table`]).
fn is_planned(planned: &[String], warehouse: Option<Warehouse>, table: &str) -> bool {
    planned
        .iter()
        .any(|name| same_table(warehouse, table, name))
}

/// Whether `left` and `right` name one table on `warehouse`: ignoring case where it resolves table names so (DuckDB), else when it stores both under one name (Snowflake's `raw_scores` is `RAW_SCORES`); exactly when the warehouse is unknown.
fn same_table(warehouse: Option<Warehouse>, left: &str, right: &str) -> bool {
    let Some(warehouse) = warehouse else {
        return left == right;
    };
    let adapter = sql_adapter(warehouse);
    match adapter.identifiers_ignore_case() {
        true => left.eq_ignore_ascii_case(right),
        false => adapter.stored_table_name(left) == adapter.stored_table_name(right),
    }
}

/// `sqlload plan`'s lines as shown under a load: no blank lines, `sqlload` command hints or closing summary.
pub(crate) fn shown_plan_lines(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .filter(|line| !line.trim().is_empty() && !is_summary(line))
        .map(|line| without_command(&line).to_owned())
        .collect()
}

fn is_summary(line: &str) -> bool {
    PLAN_SUMMARY_MARKS.iter().any(|mark| line.starts_with(mark))
}

fn without_command(line: &str) -> &str {
    match line.rfind(SQLLOAD_COMMAND) {
        Some(index)
            if line[index + SQLLOAD_COMMAND.len()..]
                .chars()
                .all(|character| character.is_ascii_lowercase()) =>
        {
            line[..index].trim_end()
        }
        _ => line,
    }
}

/// `messages` as SQLBuild shows them, about the project's one load: its settings named as `load:` names them.
pub(crate) fn load_messages(project: &ProjectConfig, messages: Vec<String>) -> Vec<String> {
    let Some(load) = project.sources.keys().next() else {
        return messages;
    };
    messages
        .into_iter()
        .map(|message| load_message(load, &message))
        .collect()
}

/// What `plan`, a sink's plan from its model's column names, changes in its table for the columns the model dropped: each dropped or rebuilt table object and new key, split as SQLLoad words it (`change  name  (detail)`), and SQLLoad's refusal to drop one; a table blocked for another reason is left unchecked, with why; else the plan's problems, as it checked nothing.
pub(crate) fn sink_changes(plan: &ProjectPlan) -> Result<SinkChanges, String> {
    if !plan.problems.is_empty() {
        return Err(plan.problems.join("; "));
    }
    let mut found = SinkChanges::default();
    for table in &plan.tables {
        if let Some(blocked) = &table.schema.blocked {
            let drops: bool = blocked
                .reasons
                .iter()
                .all(|reason| reason.starts_with(DROP_REFUSAL_PREFIX));
            if drops {
                found.refusal = Some(blocked.message());
            } else {
                found.unchecked = Some(blocked.message());
            }
        }
        let TableAction::Alter(changes) = &table.schema.action else {
            continue;
        };
        found.changes.extend(
            changes
                .iter()
                .filter(|change| {
                    matches!(change, ColumnChange::Remove(_) | ColumnChange::Rekey { .. })
                })
                .map(sink_change),
        );
    }
    Ok(found)
}

/// `change` as SQLLoad's plan words it, `change  name  (detail)`, split into its parts.
pub(crate) fn sink_change(change: &ColumnChange) -> SinkChange {
    let line: String = change.to_string();
    let mut parts = line.splitn(3, "  ");
    SinkChange {
        change: parts.next().unwrap_or_default().to_owned(),
        name: parts.next().unwrap_or_default().to_owned(),
        detail: parts.next().map(|detail| {
            detail
                .strip_prefix('(')
                .and_then(|detail| detail.strip_suffix(')'))
                .unwrap_or(detail)
                .to_owned()
        }),
    }
}
