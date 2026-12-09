//! The user's own `query_tag` text each planned SQL node's statements carry.

use std::collections::{BTreeMap, BTreeSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_model_config::query_tags::constants::{QUERY_TAG_ERROR_CODE, QUERY_TAG_KEY};
use sqlbuild_model_config::query_tags::main::query_tag_problem::query_tag_problem;
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;
use sqlbuild_python_project::planner_phases::main::config_str::config_str;

use crate::compile_driver::models::PlannedJobSettings;

/// Each SQL node's tag text: `--query-tag`, else its model's own `query_tag`, else its jobs'; a test's only when all its nodes agree. Text the target's warehouse would refuse or cut fails (`C262`).
pub fn node_query_tags<'py>(
    (project, discovered): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (plan, options): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    job_settings: Option<&PlannedJobSettings>,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = project.py();
    let tags: Bound<'py, PyDict> = PyDict::new(py);
    let flag: Option<String> = optional_text(&native_field(options, QUERY_TAG_KEY)?)?;
    let mut models: BTreeMap<ObjectKey, String> = BTreeMap::new();
    if flag.is_none() {
        for model in native_field(project, "models")?.try_iter()? {
            let model: Bound<'py, PyAny> = model?;
            if let Some(text) = config_str(&model, QUERY_TAG_KEY)? {
                models.insert(native_key(&native_field(&model, "key")?)?, text);
            }
        }
    }
    let tag = |key: &ObjectKey| -> Option<(String, String)> {
        if let Some(text) = &flag {
            return Some(("--query-tag".to_owned(), text.clone()));
        }
        if let Some(text) = models.get(key) {
            return Some((format!("model {}", key.1), text.clone()));
        }
        let text: &str = job_settings?.query_tag(key)?;
        let jobs: &[String] = job_settings?
            .settings
            .node_jobs
            .get(key)
            .map_or(&[], Vec::as_slice);
        Some((format!("job {}", jobs.join(", ")), text.to_owned()))
    };
    let mut checked: BTreeSet<String> = BTreeSet::new();
    let adapter: Option<String> = optional_text(&resolve_effective_adapter_name(
        &native_field(discovered, "project_config")?,
        &native_field(discovered, "local_config")?,
    )?)?;
    let mut check = |(source, text): &(String, String)| -> PyResult<()> {
        if !checked.insert(text.clone()) {
            return Ok(());
        }
        match query_tag_problem(text, adapter.as_deref()) {
            None => Ok(()),
            Some(problem) => Err(new_error(
                py,
                ErrorId::CliUser,
                &format!("{source}: {problem}"),
                (Some(QUERY_TAG_ERROR_CODE), None),
            )),
        }
    };
    for key in native_field(plan, "execution_order")?.try_iter()? {
        let key: Bound<'py, PyAny> = key?;
        if let Some(found) = tag(&native_key(&key)?) {
            check(&found)?;
            tags.set_item(key, found.1)?;
        }
    }
    for entry in native_field(plan, "test_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let mut covered: BTreeSet<Option<String>> = BTreeSet::new();
        for dep in native_field(&entry, "scope_deps")?.try_iter()? {
            covered.insert(tag(&native_key(&dep?)?).map(|(_, text)| text));
        }
        let key: Bound<'py, PyAny> = native_field(&entry, "key")?;
        match covered.into_iter().collect::<Vec<_>>().as_slice() {
            [Some(text)] => tags.set_item(key, text)?,
            _ if tags.contains(&key)? => tags.del_item(key)?,
            _ => {}
        }
    }
    Ok(tags)
}
