//! The configuration section of `sqb debug`.

use crate::debug_report::constants::NOT_CONFIGURED;
use crate::debug_report::models::{DebugProjectFacts, WarehouseCheck};
use dagnet_project::debug_report::main::project_lines::project_lines;
use dagnet_project::debug_report::models::{DebugLine, DebugStatus};

fn warehouse_line(check: &WarehouseCheck) -> DebugLine {
    match check {
        WarehouseCheck::NotUsed {
            group,
            adapter_name,
            source,
        } => DebugLine::checked(
            &format!("{group} warehouse"),
            &format!("not used (adapter {adapter_name})"),
            (DebugStatus::Skip, Some(source)),
        ),
        WarehouseCheck::NotApplied {
            group,
            adapter_name,
            source,
        } => DebugLine::checked(
            &format!("{group} warehouse"),
            &format!("not applied: {adapter_name} has no warehouse"),
            (DebugStatus::Skip, Some(source)),
        ),
        WarehouseCheck::Unresolved { group, error } => DebugLine::checked(
            &format!("{group} warehouse"),
            &format!("error: {error}"),
            (DebugStatus::Error, Some("unresolved")),
        ),
        WarehouseCheck::Resolved {
            group,
            warehouse,
            source,
        } => DebugLine::resolved(
            &format!("{group} warehouse"),
            warehouse.as_deref().unwrap_or("not set"),
            source,
        ),
    }
}

/// Project file, local config, project, adapter, target, namespace and warehouse lines.
#[must_use]
pub fn debug_configuration_lines(
    facts: &DebugProjectFacts,
    warehouses: &[WarehouseCheck],
) -> Vec<DebugLine> {
    let mut lines = project_lines(
        (&facts.project_file, facts.local_file.as_deref()),
        facts.env_file.as_ref(),
        &facts.project_name,
    );
    lines.extend([
        DebugLine::resolved("adapter", &facts.adapter_name, "found"),
        DebugLine::resolved(
            "target",
            facts.target_name.as_deref().unwrap_or("default"),
            "resolved",
        ),
        DebugLine::resolved(
            "connection",
            facts.connection_name.as_deref().unwrap_or("inline"),
            "resolved",
        ),
        DebugLine::resolved(
            "database",
            facts.database.as_deref().unwrap_or(NOT_CONFIGURED),
            "resolved",
        ),
        DebugLine::resolved(
            "schema",
            facts.schema.as_deref().unwrap_or(NOT_CONFIGURED),
            "resolved",
        ),
    ]);
    lines.extend(warehouses.iter().map(warehouse_line));
    lines
}
