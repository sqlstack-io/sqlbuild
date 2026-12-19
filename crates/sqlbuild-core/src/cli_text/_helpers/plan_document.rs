//! The full-refresh and incremental bodies of the text plan.

use crate::cli_text::_helpers::layout::surface_header;
use crate::cli_text::_helpers::plan_sections::{
    audit_gate_lines, audit_lines, connection_function_lines, full_refresh_count_lines,
    functions_lines, load_lines, name_section_lines, not_run_audit_lines, plan_name_width,
    provider_usage_lines, pruned_lines, python_entry_lines, ready_summary, reason_group_lines,
    remaining_stale_lines, routine_model_lines, seed_lines, source_freshness_lines,
    source_load_lines, warning_lines,
};
use crate::cli_text::_helpers::tree_rows::treeify;
use crate::cli_text::constants::{
    FUNCTIONS_TITLE, IGNORED_AUDIT_FAILURES_NOTICE, PLAN_READY_TITLE, PRE_SQL_INGRESS_PHASE,
    PYTHON_INGRESS_TITLE, PYTHON_READ_SIDE_TITLE, READ_SIDE_PHASE, SQL_TESTS_TITLE,
};
use crate::cli_text::models::{
    CliStyle, ModelPlanText, NamedWarehouseText, PlanTextReport, WarehousePlacement,
};
use crate::plan_display::main::format_run_tests::format_run_tests;

/// `job a` or `jobs a, b`.
fn job_list(jobs: &[String]) -> String {
    let noun: &str = if jobs.len() == 1 { "job" } else { "jobs" };
    format!("{noun} {}", jobs.join(", "))
}

fn header_lines(report: &PlanTextReport, full_refresh: bool) -> Vec<String> {
    let style: CliStyle = CliStyle { use_color: true };
    let mut lines: Vec<String> = Vec::new();
    if report.include_header {
        lines.push(surface_header(
            style,
            PLAN_READY_TITLE,
            &ready_summary(report, full_refresh),
        ));
    }
    if report.ignore_audit_failures {
        lines.push(style.warning(IGNORED_AUDIT_FAILURES_NOTICE));
    } else if !report.ignore_audit_failure_jobs.is_empty() {
        lines.push(style.warning(&format!(
            "{IGNORED_AUDIT_FAILURES_NOTICE} for the audits of {}",
            job_list(&report.ignore_audit_failure_jobs)
        )));
    }
    if !report.run_tests_sources.is_empty() {
        lines.push(format!(
            "{SQL_TESTS_TITLE}: {}",
            format_run_tests(&report.run_tests_sources)
        ));
    }
    if !report.build_functions_sources.is_empty() {
        lines.push(format!(
            "{FUNCTIONS_TITLE}: {}",
            format_run_tests(&report.build_functions_sources)
        ));
    }
    for NamedWarehouseText {
        owner,
        name,
        placement,
    } in &report.job_warehouses
    {
        lines.push(match placement {
            WarehousePlacement::Applied(warehouse) => {
                format!("Nodes of job {owner} run on warehouse {warehouse} ({name})")
            }
            WarehousePlacement::NotApplied(reason) => {
                format!("Warehouse {name} of job {owner} is not applied: {reason}")
            }
        });
    }
    for NamedWarehouseText {
        owner,
        name,
        placement,
    } in &report.model_warehouses
    {
        lines.push(match placement {
            WarehousePlacement::Applied(warehouse) => {
                format!("Model {owner} runs on warehouse {warehouse} ({name})")
            }
            WarehousePlacement::NotApplied(reason) => {
                format!("Warehouse {name} of model {owner} is not applied: {reason}")
            }
        });
    }
    lines
}

/// Every active model is a full refresh: counts by materialization instead of detail.
pub(crate) fn full_refresh_lines(
    report: &PlanTextReport,
    active: &[&ModelPlanText],
) -> Vec<String> {
    let width: usize = plan_name_width(report);
    let mut lines: Vec<String> = header_lines(report, true);
    lines.extend(provider_usage_lines(report));
    lines.extend(python_entry_lines(
        (report, PRE_SQL_INGRESS_PHASE, PYTHON_INGRESS_TITLE),
        width,
    ));
    lines.extend(source_load_lines(report, width));
    lines.extend(load_lines(report, width));
    lines.extend(functions_lines(report, true, width));
    lines.extend(functions_lines(report, false, width));
    if !lines.is_empty() {
        lines.push(String::new());
    }
    lines.extend(full_refresh_count_lines(active));
    lines.extend(seed_lines(report));
    lines.extend(audit_lines(report));
    lines.extend(not_run_audit_lines(report));
    lines.extend(audit_gate_lines(report));
    lines.extend(connection_function_lines(report));
    lines.extend(name_section_lines(
        "Run hooks",
        &report.run_hooks,
        &report.display,
    ));
    lines.extend(python_entry_lines(
        (report, READ_SIDE_PHASE, PYTHON_READ_SIDE_TITLE),
        width,
    ));
    lines.extend(warning_lines(report));
    lines.extend(report.pre_build_lines.iter().cloned());
    lines
}

/// Sections by change reason, drawn as trees.
pub(crate) fn incremental_lines(report: &PlanTextReport, active: &[&ModelPlanText]) -> Vec<String> {
    let width: usize = plan_name_width(report);
    let mut lines: Vec<String> = header_lines(report, false);
    if report.include_freshness_diagnostics {
        lines.extend(source_freshness_lines(report));
    }
    lines.extend(remaining_stale_lines(report));
    lines.extend(provider_usage_lines(report));
    lines.extend(pruned_lines(report));
    lines.extend(report.pre_build_lines.iter().cloned());
    lines.extend(python_entry_lines(
        (report, PRE_SQL_INGRESS_PHASE, PYTHON_INGRESS_TITLE),
        width,
    ));
    lines.extend(source_load_lines(report, width));
    lines.extend(load_lines(report, width));
    lines.extend(functions_lines(report, true, width));
    lines.extend(reason_group_lines(report, active, width));
    lines.extend(routine_model_lines(report, active, width));
    lines.extend(functions_lines(report, false, width));
    lines.extend(seed_lines(report));
    lines.extend(audit_lines(report));
    lines.extend(not_run_audit_lines(report));
    lines.extend(audit_gate_lines(report));
    lines.extend(connection_function_lines(report));
    lines.extend(name_section_lines(
        "Run hooks",
        &report.run_hooks,
        &report.display,
    ));
    lines.extend(python_entry_lines(
        (report, READ_SIDE_PHASE, PYTHON_READ_SIDE_TITLE),
        width,
    ));
    let mut lines: Vec<String> = treeify(lines);
    lines.extend(warning_lines(report));
    lines
}
