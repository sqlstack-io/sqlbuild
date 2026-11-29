//! The native `(resource type, name)` pairs of a sequence of `CompiledObjectKey`s.

use crate::graph::main::nodes::native_key::native_key;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// The native `(resource type, name)` pair of each `CompiledObjectKey` in `keys`, in order.
pub fn native_keys(keys: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
    keys.try_iter()?.map(|key| native_key(&key?)).collect()
}
