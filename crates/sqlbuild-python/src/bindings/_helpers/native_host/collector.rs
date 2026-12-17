//! Pausing Python's cyclic garbage collector around work that allocates many short-lived objects beside a large long-lived project.

use pyo3::prelude::{Bound, PyAnyMethods, PyResult, Python};
use pyo3::types::PyModule;

/// Run `body` with the cyclic collector paused, then resume it if it ran before and collect what `body` left in the youngest generation. Each collection while `body` runs would walk the long-lived project again. A caller that lives on, such as a location runtime, resumes rather than freezing as a one-shot command's compile does, and resuming alone collects nothing until Python code allocates again, which a runtime that only plans may not do before its next plan.
pub(crate) fn collecting_after<T>(py: Python<'_>, body: impl FnOnce() -> T) -> PyResult<T> {
    let gc: Bound<'_, PyModule> = py.import("gc")?;
    let running: bool = gc.call_method0("isenabled")?.is_truthy()?;
    gc.call_method0("disable")?;
    let result: T = body();
    if running {
        gc.call_method0("enable")?;
        gc.call_method1("collect", (0,))?;
    }
    Ok(result)
}
