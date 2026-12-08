//! The plan and pipeline fields the named jobs' settings give a planned build.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_analysis::job_settings::main::setting_scope::setting_scope;
use sqlbuild_analysis::job_settings::models::SettingScope;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_project::compiled_project::constants::{
    MODEL_WAREHOUSES_KEY, RUN_TESTS_SOURCES_KEY,
};
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::{
    configured_decision, decided_tests, node_warehouses,
};
use crate::compile_driver::_helpers::jobs::named_warehouses::named_warehouses_metadata;
use crate::compile_driver::models::PlannedJobSettings;
use crate::compile_driver::types::{NamedWarehouse, PipelineFields};

const RUN_TESTS_SETTING: &str = "run_tests";
const NO_TESTS_OPTION: &str = "--no-tests";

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
    let configured: Option<(String, bool)> =
        native_field(options, "configured_run_tests")?.extract()?;
    let (plan_output, sources) = match job_settings {
        Some(job_settings) => job_settings.apply_to_plan(
            &plan_output,
            (
                &native_field(options, "cli_ignore_audit_failures")?,
                native_field(options, "ignore_audit_failures")?.is_truthy()?,
            ),
            configured.as_ref(),
        )?,
        None => decided_tests(&plan_output, |_, _| {
            Ok(configured_decision(configured.as_ref()))
        })?,
    };
    let plan_output: Bound<'py, PyAny> = with_run_tests_sources(
        plan_output,
        (sources, configured.as_ref()),
        native_field(options, "plan_sql_tests")?.is_truthy()?,
    )?;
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

/// The plan with what decided whether its SQL tests run: `--no-tests`, a job, the target or the project, which decides even when no test is selected.
fn with_run_tests_sources<'py>(
    plan_output: Bound<'py, PyAny>,
    (mut sources, configured): (BTreeMap<String, bool>, Option<&(String, bool)>),
    plan_sql_tests: bool,
) -> PyResult<Bound<'py, PyAny>> {
    if !plan_sql_tests && given_settings().contains(RUN_TESTS_SETTING) {
        sources = BTreeMap::from([(NO_TESTS_OPTION.to_owned(), false)]);
    } else if sources.is_empty()
        && let Some((source, runs)) = configured
    {
        sources.insert(source.clone(), *runs);
    }
    if sources.is_empty() {
        return Ok(plan_output);
    }
    let metadata: Bound<'py, PyDict> = native_field(&plan_output, "metadata")?
        .cast_into::<PyDict>()?
        .copy()?;
    metadata.set_item(RUN_TESTS_SOURCES_KEY, sources)?;
    replaced(&plan_output, &[("metadata", metadata.into_any())])
}
