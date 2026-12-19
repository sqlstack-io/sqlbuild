//! The graph rows of a project's model sinks: each a node downstream of its model, with no tags or folder.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

use crate::graph::constants::{MODEL_RESOURCE, SINK_RESOURCE};
use crate::graph::main::project::model_sinks::model_sinks;
use crate::graph::models::ResourceRow;

/// One graph row per sink each model in `models` lists, keyed `<model>.<sink>`, in project and header order.
pub fn sink_rows(models: &Bound<'_, PyAny>) -> PyResult<Vec<ResourceRow>> {
    let mut rows: Vec<ResourceRow> = Vec::new();
    for model in models.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        for (name, entry) in model_sinks(&model)? {
            rows.push(ResourceRow {
                key: (SINK_RESOURCE.to_owned(), format!("{name}.{}", entry.sink)),
                deps: vec![(MODEL_RESOURCE.to_owned(), name)],
                tags: Vec::new(),
                folder: None,
            });
        }
    }
    Ok(rows)
}
