//! Where a node's own `query_tag` text comes from, and the checks it must pass.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::assembly::project::types::ObjectKey;
use sqlbuild_model_config::query_tags::constants::QUERY_TAG_ERROR_CODE;
use sqlbuild_model_config::query_tags::main::query_tag_problem::query_tag_problem;
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_project::graph::main::nodes::native_key::native_key;

/// The adapter the target builds on, whose warehouse decides what tag text it accepts.
pub(crate) fn query_tag_adapter(discovered: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    optional_text(&resolve_effective_adapter_name(
        &native_field(discovered, "project_config")?,
        &native_field(discovered, "local_config")?,
    )?)
}

/// Fail (`C262`) naming `source` when the adapter's warehouse would refuse or cut `text`; each text is checked once.
pub(crate) fn check_query_tag(
    py: Python<'_>,
    (adapter, checked): (Option<&str>, &mut BTreeSet<String>),
    (source, text): (&str, &str),
) -> PyResult<()> {
    if !checked.insert(text.to_owned()) {
        return Ok(());
    }
    match query_tag_problem(text, adapter) {
        None => Ok(()),
        Some(problem) => Err(new_error(
            py,
            ErrorId::CliUser,
            &format!("{source}: {problem}"),
            (Some(QUERY_TAG_ERROR_CODE), None),
        )),
    }
}

/// Give each planned test the text all the nodes it covers agree on, and none when they differ.
pub(crate) fn agreed_test_tags<'py>(
    plan: &Bound<'py, PyAny>,
    tags: &Bound<'py, PyDict>,
    tag: impl Fn(&ObjectKey) -> Option<String>,
) -> PyResult<()> {
    for entry in native_field(plan, "test_entries")?.try_iter()? {
        let entry: Bound<'py, PyAny> = entry?;
        let mut covered: BTreeSet<Option<String>> = BTreeSet::new();
        for dep in native_field(&entry, "scope_deps")?.try_iter()? {
            covered.insert(tag(&native_key(&dep?)?));
        }
        let key: Bound<'py, PyAny> = native_field(&entry, "key")?;
        match covered.into_iter().collect::<Vec<_>>().as_slice() {
            [Some(text)] => tags.set_item(key, text)?,
            _ if tags.contains(&key)? => tags.del_item(key)?,
            _ => {}
        }
    }
    Ok(())
}
