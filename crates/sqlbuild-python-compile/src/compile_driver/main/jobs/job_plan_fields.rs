//! The plan and pipeline fields the named jobs' settings give a planned build.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::job_settings::main::setting_scope::setting_scope;
use sqlbuild_analysis::job_settings::models::SettingScope;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::node_warehouses;
use crate::compile_driver::models::PlannedJobSettings;
use crate::compile_driver::types::PipelineFields;

/// The plan with the jobs' settings applied, and their limits and the nodes' warehouses (`models`, each model's own, over the jobs') as pipeline fields.
pub fn job_plan_fields<'py>(
    (job_settings, models): (Option<&PlannedJobSettings>, &BTreeMap<ObjectKey, String>),
    plan_output: Bound<'py, PyAny>,
    options: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, PipelineFields<'py>)> {
    let Some(job_settings) = job_settings else {
        if models.is_empty() {
            return Ok((plan_output, Vec::new()));
        }
        let (nodes, python) = node_warehouses(&plan_output, None, models)?;
        return Ok((
            plan_output,
            vec![
                ("node_warehouses", nodes.into_any()),
                ("python_node_warehouses", python.into_any()),
            ],
        ));
    };
    let plan_output: Bound<'py, PyAny> = job_settings.apply_to_plan(
        &plan_output,
        (
            &native_field(options, "cli_ignore_audit_failures")?,
            native_field(options, "ignore_audit_failures")?.is_truthy()?,
        ),
    )?;
    let (limits, node_jobs) = job_settings.job_limits(
        &plan_output,
        given_settings()
            .iter()
            .any(|name| setting_scope(name) == SettingScope::JobLimit),
    )?;
    let (nodes, python) = node_warehouses(&plan_output, Some(job_settings), models)?;
    Ok((
        plan_output,
        vec![
            ("job_limits", limits.into_any()),
            ("node_jobs", node_jobs.into_any()),
            ("node_warehouses", nodes.into_any()),
            ("python_node_warehouses", python.into_any()),
        ],
    ))
}
