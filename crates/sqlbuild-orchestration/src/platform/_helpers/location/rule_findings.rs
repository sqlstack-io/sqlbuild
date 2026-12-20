//! The bounds a location's reported rule findings must stay within.

use crate::platform::constants::{
    MAX_PUBLISH_ERROR_CHARS, MAX_REPORTED_DEPLOY_CHARS, MAX_REPORTED_RULE_FINDINGS,
    MAX_RULE_FINDING_CHARS,
};
use crate::platform::models::{LocationHealth, LocationHealthReport};
use dagnet_store::store::errors::ControlError;

/// Refuse a compile failure whose error, commit, image or rule findings exceed the reported bounds.
pub(crate) fn check_rule_findings(report: &LocationHealthReport) -> Result<(), ControlError> {
    let LocationHealth::CompileFailed {
        rules,
        error,
        git_revision,
        image_id,
        ..
    } = &report.health
    else {
        return Ok(());
    };
    let longer = |text: &Option<String>, limit: usize| {
        text.as_deref()
            .is_some_and(|text| text.chars().count() > limit)
    };
    if longer(error, MAX_PUBLISH_ERROR_CHARS)
        || longer(git_revision, MAX_REPORTED_DEPLOY_CHARS)
        || longer(image_id, MAX_REPORTED_DEPLOY_CHARS)
    {
        return Err(ControlError::Invalid(
            "location load error, commit or image exceeds the reported bounds".into(),
        ));
    }
    let Some(rules) = rules else {
        return Ok(());
    };
    let oversized = |text: &str| text.chars().count() > MAX_RULE_FINDING_CHARS;
    if rules.findings.len() > MAX_REPORTED_RULE_FINDINGS
        || rules.finding_count < rules.findings.len() as u64
        || rules.findings.iter().any(|finding| {
            oversized(&finding.code)
                || oversized(&finding.message)
                || finding.path.as_deref().is_some_and(oversized)
        })
    {
        return Err(ControlError::Invalid(
            "location rule findings exceed the reported bounds".into(),
        ));
    }
    Ok(())
}
