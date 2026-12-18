//! Switches of the text plan document.

/// How the text plan renders.
#[derive(Debug, Default)]
pub struct PlanTextFlags {
    pub full_refresh: bool,
    pub use_color: bool,
    pub include_header: bool,
    pub include_direct_freshness_diagnostics: bool,
    pub include_completion: bool,
    pub changed_sections: Option<String>,
}
