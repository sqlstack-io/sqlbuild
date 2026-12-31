//! The plan and pipeline fields the named jobs' settings give a planned build.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::job_settings::main::setting_scope::setting_scope;
use sqlbuild_analysis::job_settings::models::SettingScope;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_project::compiled_project::constants::MODEL_WAREHOUSES_KEY;
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::node_warehouses;
use crate::compile_driver::_helpers::jobs::named_warehouses::named_warehouses_metadata;
use crate::compile_driver::_helpers::jobs::run_tests_sources::planned_tests;
use crate::compile_driver::models::PlannedJobSettings;
use crate::compile_driver::types::{NamedWarehouse, PipelineFields};

/// The plan with the jobs' settings and the models' own warehouses (`models`, over the jobs') recorded, and their limits and the nodes' warehouses as pipeline fields.
pub fn job_plan_fields<'py>(
    (job_settings, models): (
        Option<&PlannedJobSettings>,
        &BTreeMap<ObjectKey, NamedWarehouse>,
    ),
    plan_output: Bound<'py, PyAny>,
    options: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, PipelineFields<'py>)> {
    let plan_output: Bound<'py, PyAny> = if models.is_empty() {
        plan_output
    } else {
        let metadata: Bound<'py, PyDict> = native_field(&plan_output, "metadata")?
            .cast_into::<PyDict>()?
            .copy()?;
        metadata.set_item(
            MODEL_WAREHOUSES_KEY,
            named_warehouses_metadata(
                plan_output.py(),
                models
                    .iter()
                    .map(|(key, warehouse)| (key.1.as_str(), warehouse)),
            )?,
        )?;
        replaced(&plan_output, &[("metadata", metadata.into_any())])?
    };
    let plan_output: Bound<'py, PyAny> = planned_tests(plan_output, job_settings, options)?;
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
    let (limits, node_jobs) = job_settings.job_limits(
        &plan_output,
        given_settings()
            .iter()
            .any(|name| setting_scope(name) == SettingScope::JobLimit),
    )?;
    let (nodes, python) = node_warehouses(&plan_output, Some(job_settings), models)?;
    let (retries, python_retries) = job_settings.node_retries(plan_output.py())?;
    Ok((
        plan_output,
        vec![
            ("job_limits", limits.into_any()),
            ("node_jobs", node_jobs.into_any()),
            ("node_retries", retries.into_any()),
            ("python_node_retries", python_retries.into_any()),
            ("node_warehouses", nodes.into_any()),
            ("python_node_warehouses", python.into_any()),
        ],
    ))
}
