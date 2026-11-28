//! The graph rows of a project's loads: each a node depending on what its `depends_on` names in SQL, with no tags or folder.

use crate::graph::constants::LOAD_RESOURCE;
use crate::graph::main::nodes::native_key::native_key;
use crate::graph::models::ResourceRow;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// One graph row per `CompiledLoad` in `loads`, in project order.
pub fn load_rows(loads: &Bound<'_, PyAny>) -> PyResult<Vec<ResourceRow>> {
    loads
        .try_iter()?
        .map(|load| {
            let load: Bound<'_, PyAny> = load?;
            Ok(ResourceRow {
                key: (
                    LOAD_RESOURCE.to_owned(),
                    native_field(&load, "name")?.extract()?,
                ),
                deps: native_field(&load, "deps")?
                    .try_iter()?
                    .map(|key| native_key(&key?))
                    .collect::<PyResult<_>>()?,
                tags: Vec::new(),
                folder: None,
            })
        })
        .collect()
}
