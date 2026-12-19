//! The adapter callables a fingerprint read goes through.

use pyo3::prelude::{Bound, PyAny};

/// The adapter's `render_read_latest_fingerprints_sql`, its connection and its `execute`.
pub type FingerprintAccess<'py> = (
    Option<Bound<'py, PyAny>>,
    Option<Bound<'py, PyAny>>,
    Option<Bound<'py, PyAny>>,
);
