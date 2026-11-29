//! What resolving loads' `job:` and `tag:` dependencies reads from a compile in progress.

use std::collections::BTreeMap;

use crate::graph::_helpers::project::record_rows::{
    DescribeResource, function_tags, model_tags, resource_rows, seed_tags, source_tags,
};
use crate::graph::_helpers::python_nodes::python_selection::source_loaders;
use crate::graph::models::ResourceRow;
use crate::graph::types::SourceLoader;
use crate::job_settings::main::declared_jobs::declared_jobs;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_analysis::graph::models::JobSelection;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The graph rows of `fields`' models, sources, seeds and functions, and the loader of each source.
pub(crate) fn resources(
    fields: &Bound<'_, PyDict>,
) -> PyResult<(Vec<ResourceRow>, Vec<SourceLoader>)> {
    let mut rows: Vec<ResourceRow> = Vec::new();
    let collections: [(&str, DescribeResource); 4] = [
        ("models", model_tags),
        ("sources", source_tags),
        ("seeds", seed_tags),
        ("functions", function_tags),
    ];
    for (collection, describe) in collections {
        if let Some(resources) = fields.get_item(collection)? {
            rows.extend(resource_rows(&resources, describe)?);
        }
    }
    let sources: Vec<SourceLoader> = match fields.get_item("sources")? {
        Some(sources) => source_loaders(&sources)?,
        None => Vec::new(),
    };
    Ok((rows, sources))
}

/// The project's declared jobs; none when discovery ran without a project directory.
pub(crate) fn job_catalog(
    discovered: &Bound<'_, PyAny>,
) -> PyResult<BTreeMap<String, JobSelection>> {
    let project_dir: Bound<'_, PyAny> = native_field(discovered, "project_dir")?;
    if project_dir.is_none() {
        return Ok(BTreeMap::new());
    }
    declared_jobs(&project_dir)
}

/// Whether the project's settings allow warehouse round trips.
pub(crate) fn round_trips_allowed(fields: &Bound<'_, PyDict>) -> PyResult<bool> {
    match fields.get_item("settings")? {
        Some(settings) => native_field(&settings, "allow_warehouse_round_trips")?.extract(),
        None => Ok(false),
    }
}
