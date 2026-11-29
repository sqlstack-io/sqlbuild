//! A new `CompiledObjectKey` record for a graph key.

use crate::records::main::construct::enum_member::enum_member;
use crate::records::main::construct::new_record_with::new_record_with;
use crate::records::types::RecordId;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::PyString;

/// A new `CompiledObjectKey` record for the graph key `(kind, name)`, its kind a lower-case resource type.
pub fn new_object_key<'py>(
    py: Python<'py>,
    (kind, name): (&str, &str),
) -> PyResult<Bound<'py, PyAny>> {
    new_record_with(
        py,
        RecordId::CompiledObjectKey,
        &[
            (
                "resource_type",
                enum_member(
                    py,
                    RecordId::CompiledResourceType,
                    &kind.to_ascii_uppercase(),
                )?,
            ),
            ("name", PyString::new(py, name).into_any()),
        ],
    )
}
