//! The dialect a raw diff query is read with to check it is read-only.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// The adapter's declared dialect when SQLBabel reads it, or why the `label` query cannot be checked.
pub fn read_only_dialect(label: &str, declared: Option<&str>) -> Result<String, String> {
    let declared: Option<&str> = declared.filter(|name| !name.is_empty());
    let reason: String = match declared {
        Some(name) if matches!(analysis_route(Some(name)), AnalysisRoute::Native(_)) => {
            return Ok(name.to_owned());
        }
        Some(name) => format!("SQLBabel has no parser for the adapter's dialect '{name}'"),
        None => "the adapter sets no SQL analysis dialect".to_owned(),
    };
    Err(format!(
        "{label} query cannot be checked as read-only: {reason}"
    ))
}
