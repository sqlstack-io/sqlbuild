//! A singular audit's severity, then its run scope, with Python's errors.

use crate::audits::_helpers::policies::{resolve_run_scope, resolve_severity};
use crate::audits::constants::SINGULAR_RUN_SCOPE;
use crate::audits::models::PolicySource;

/// `(severity, run scope)`, or the first error resolving them. The run scope is the audit header's own, else `final`: the project's default run scope is for attached audits.
pub fn resolve_audit_policies(
    severity: (Option<&str>, Option<&str>, &str),
    run_scope: Option<&str>,
) -> Result<(&'static str, String), String> {
    let (instance_severity, default_severity, audit_label) = severity;
    let severity: &'static str =
        resolve_severity(instance_severity, default_severity, audit_label)?;
    let run_scope: String = match resolve_run_scope(run_scope, None)? {
        PolicySource::Instance => run_scope.unwrap_or_default().to_owned(),
        PolicySource::Default | PolicySource::Fallback => SINGULAR_RUN_SCOPE.to_owned(),
    };
    Ok((severity, run_scope))
}
