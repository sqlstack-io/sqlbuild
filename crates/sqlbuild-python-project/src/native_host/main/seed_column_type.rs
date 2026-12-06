//! A seed column's declared type as the adapter loads it.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};

/// `declared`, the type a seed column declares, as `adapter` loads it with `sqb seed`.
pub fn seed_column_type(adapter: &Bound<'_, PyAny>, declared: &str) -> PyResult<String> {
    adapter
        .call_method1("render_seed_column_type", (declared,))?
        .extract()
}
