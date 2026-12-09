//! Which SQL tests a planned build runs, and what decided it: `--no-tests`, a job, the target or the project.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_project::compiled_project::constants::RUN_TESTS_SOURCES_KEY;
use sqlbuild_python_project::job_settings::main::given_settings::given_settings;

use crate::compile_driver::_helpers::jobs::job_node_settings::{
    configured_decision, decided_tests,
};
use crate::compile_driver::models::PlannedJobSettings;

const RUN_TESTS_SETTING: &str = "run_tests";
const NO_TESTS_OPTION: &str = "--no-tests";

/// The plan without the SQL tests its jobs or the configuration turn off, and, unless audit failures are decided on the command line, the jobs' `ignore_audit_failures`.
pub(crate) fn planned_tests<'py>(
    plan_output: Bound<'py, PyAny>,
    job_settings: Option<&PlannedJobSettings>,
    options: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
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
    with_run_tests_sources(
        plan_output,
        (sources, configured.as_ref()),
        native_field(options, "plan_sql_tests")?.is_truthy()?,
    )
}

/// The plan with what decided whether its SQL tests run, which decides even when no test is selected; nothing for a command that plans no tests.
fn with_run_tests_sources<'py>(
    plan_output: Bound<'py, PyAny>,
    (mut sources, configured): (BTreeMap<String, bool>, Option<&(String, bool)>),
    plan_sql_tests: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let given: bool = given_settings().contains(RUN_TESTS_SETTING);
    if !plan_sql_tests && !given {
        return Ok(plan_output);
    }
    if !plan_sql_tests {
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
