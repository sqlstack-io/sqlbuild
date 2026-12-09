//! The user's own `query_tag` text each planned SQL node's statements carry.

use std::collections::{BTreeMap, BTreeSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_model_config::query_tags::constants::QUERY_TAG_KEY;
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;

use crate::compile_driver::_helpers::jobs::model_settings::model_settings;
use crate::compile_driver::_helpers::jobs::query_tag_sources::{
    agreed_test_tags, check_query_tag, query_tag_adapter,
};
use crate::compile_driver::models::PlannedJobSettings;

/// Each SQL node's tag text: `--query-tag`, else its model's own `query_tag`, else its jobs'; a test's only when all its nodes agree. Text the target's warehouse would refuse or cut fails (`C262`).
pub fn node_query_tags<'py>(
    (project, discovered): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (plan, options): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    job_settings: Option<&PlannedJobSettings>,
) -> PyResult<Bound<'py, PyDict>> {
    let py: Python<'py> = project.py();
    let flag: Option<String> = optional_text(&native_field(options, QUERY_TAG_KEY)?)?;
    let models: BTreeMap<ObjectKey, String> = match flag {
        Some(_) => BTreeMap::new(),
        None => model_settings(project, QUERY_TAG_KEY)?
            .into_iter()
            .collect(),
    };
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
    let adapter: Option<String> = query_tag_adapter(discovered)?;
    let mut checked: BTreeSet<String> = BTreeSet::new();
    let tags: Bound<'py, PyDict> = PyDict::new(py);
    for key in native_field(plan, "execution_order")?.try_iter()? {
        let key: Bound<'py, PyAny> = key?;
        if let Some((source, text)) = tag(&native_key(&key)?) {
            check_query_tag(py, (adapter.as_deref(), &mut checked), (&source, &text))?;
            tags.set_item(key, text)?;
        }
    }
    agreed_test_tags(plan, &tags, |key| tag(key).map(|(_, text)| text))?;
    Ok(tags)
}
