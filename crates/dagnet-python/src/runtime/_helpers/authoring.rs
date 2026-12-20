//! Python declaration locations and retry delays.

use crate::runtime::constants::CONSTRUCTING_MODULES;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python, pyfunction};
use pyo3::types::{PyDict, PyDictMethods};

/// The file and line of the author's code constructing a declaration; `None` for code without a source file.
#[pyfunction]
pub(crate) fn declaration_site(py: Python<'_>) -> PyResult<Option<(String, u32)>> {
    let mut frame = py.import("sys")?.call_method1("_getframe", (0,))?;
    while !frame.is_none() {
        let module: Option<String> = frame
            .getattr("f_globals")?
            .cast::<PyDict>()?
            .get_item("__name__")?
            .map(|name| name.extract())
            .transpose()?;
        if !module.is_some_and(|module| CONSTRUCTING_MODULES.contains(&module.as_str())) {
            let file: String = frame.getattr("f_code")?.getattr("co_filename")?.extract()?;
            let line: u32 = frame.getattr("f_lineno")?.extract()?;
            return Ok((!file.starts_with('<')).then_some((file, line)));
        }
        frame = frame.getattr("f_back")?;
    }
    Ok(None)
}

/// The delay before retry `retry_index`: exponential backoff, capped, and jittered by `random`.
#[pyfunction]
#[pyo3(signature = (*, retry_policy, retry_index))]
pub(crate) fn retry_delay_seconds<'py>(
    retry_policy: &Bound<'py, PyAny>,
    retry_index: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let initial: Bound<'py, PyAny> = retry_policy.getattr("initial_delay_seconds")?;
    let growth: Bound<'py, PyAny> = retry_policy
        .getattr("backoff_multiplier")?
        .pow(retry_index, retry_policy.py().None())?;
    let mut delay: Bound<'py, PyAny> = initial.mul(growth)?;
    let maximum: Bound<'py, PyAny> = retry_policy.getattr("max_delay_seconds")?;
    if !maximum.is_none() && maximum.lt(&delay)? {
        delay = maximum;
    }
    if retry_policy.getattr("jitter")?.is_truthy()? {
        return retry_policy
            .py()
            .import("random")?
            .getattr("uniform")?
            .call1((0, delay));
    }
    Ok(delay)
}
