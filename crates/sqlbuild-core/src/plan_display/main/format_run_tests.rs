//! What decided whether a build's SQL unit tests run.

/// `off (target prod), on (job nightly)`: each source's value, off first.
#[must_use]
pub fn format_run_tests(sources: &[(String, bool)]) -> String {
    let mut ordered: Vec<&(String, bool)> = sources.iter().collect();
    ordered.sort_by_key(|(source, runs)| (*runs, source.as_str()));
    ordered
        .iter()
        .map(|(source, runs)| format!("{} ({source})", if *runs { "on" } else { "off" }))
        .collect::<Vec<_>>()
        .join(", ")
}
