//! `sqlload_clickhouse_load_settings`: the settings the pinned SQLLoad loads into ClickHouse with.

use pyo3::prelude::pyfunction;
use sqlload::adapters::clickhouse::constants::{INSERT_SETTINGS, SESSION_SETTINGS};

/// Each setting and value SQLLoad runs its ClickHouse statements and inserts with, as the pinned SQLLoad publishes them.
#[pyfunction]
pub(crate) fn sqlload_clickhouse_load_settings() -> Vec<(&'static str, &'static str)> {
    SESSION_SETTINGS
        .iter()
        .chain(INSERT_SETTINGS)
        .copied()
        .collect()
}
