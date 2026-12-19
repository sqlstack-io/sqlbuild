//! A target's failed deploy: the newest load its location reported failing after the current publication.

use chrono::{DateTime, Utc};

use crate::platform::models::{FailedDeploy, LocationHealth, LocationHealthObservation};

/// The newest compile failure in `observations`, newest first, received after `published_at`; none once a later publication succeeded.
pub(crate) fn failed_deploy(
    observations: &[LocationHealthObservation],
    published_at: Option<DateTime<Utc>>,
) -> Option<FailedDeploy> {
    observations
        .iter()
        .filter(|observation| published_at.is_none_or(|at| observation.received_at > at))
        .find_map(|observation| match &observation.report.health {
            LocationHealth::CompileFailed {
                rules,
                error,
                git_revision,
                image_id,
                ..
            } => Some(FailedDeploy {
                git_revision: git_revision.clone(),
                image_id: image_id.clone(),
                attempted_at: observation.received_at,
                error: error.clone(),
                rules: rules.clone(),
            }),
            _ => None,
        })
}
