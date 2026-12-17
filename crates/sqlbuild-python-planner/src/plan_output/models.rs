//! Typed inputs of the text and JSON plan documents.

use pyo3::prelude::{Bound, PyAny};

/// What the text plan renders; `None` options take the Python entry's defaults.
pub struct PlanTextOptions<'py> {
    pub plan: Bound<'py, PyAny>,
    pub full_refresh: bool,
    pub use_color: bool,
    pub include_header: bool,
    pub display_options: Option<Bound<'py, PyAny>>,
    pub python_plan_entries: Option<Bound<'py, PyAny>>,
    pub include_direct_freshness_diagnostics: bool,
    pub include_completion: bool,
    pub changed_sections: Option<String>,
}

/// What the JSON plan renders.
pub struct PlanJsonOptions<'py> {
    pub plan: Bound<'py, PyAny>,
    pub python_plan_entries: Option<Bound<'py, PyAny>>,
    pub synced_copy: Option<Bound<'py, PyAny>>,
    pub changed: Option<Bound<'py, PyAny>>,
}
