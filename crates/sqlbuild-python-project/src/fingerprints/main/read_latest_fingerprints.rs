//! The latest fingerprint per node identity, read with the adapter-rendered latest-row SQL.

use crate::fingerprints::_helpers::storage_io;
use crate::fingerprints::models::LatestFingerprintRead;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// The latest fingerprint per node identity, read with the adapter-rendered latest-row SQL.
#[inline]
pub fn read_latest_fingerprints(read: LatestFingerprintRead<'_>) -> PyResult<Bound<'_, PyAny>> {
    storage_io::read_latest_fingerprints(read)
}
