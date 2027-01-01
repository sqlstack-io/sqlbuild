//! A build naming jobs with no group runs as one job's run, or as an ad hoc group of the jobs, each member a run of its job.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::adhoc_groups::models::{AdhocGroup, AdhocMember, NamedJob};
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::declarations::types::JobDefinition;
use crate::declarations::types::JobGroupDefinition;
use crate::runs::constants::ADHOC_GROUP_LABEL;
use crate::runs::models::RunRequest;
use dagnet_server::runs::models::RunKind;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The run `together`, the authorized build of the `named` jobs frozen as `members`, launches: the run of the one job it names, frozen as the ad hoc build of it with the job's job concurrency limits and narrowing; otherwise a group run of the jobs whose members run as the jobs' own runs, each frozen the same way, in the order and with the waits `named` gives.
pub(crate) async fn named_jobs_run(
    transaction: ControlTransaction,
    (together, named, members): (&RunRequest, &[NamedJob], &[(String, RunRequest)]),
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let (transaction, mut frozen) = frozen_definitions(transaction, [together.snapshot_id]).await?;
    let definitions = frozen.take(together.snapshot_id)?;
    if let ([only], [(_, member)]) = (named, members) {
        let job = definitions.jobs.get(&only.job).ok_or_else(|| {
            ControlError::Invalid(format!(
                "job {} is absent from the pinned snapshot",
                only.job
            ))
        })?;
        let run = RunRequest {
            kind: RunKind::Job,
            job_key: Some(only.job.clone()),
            job_concurrency_limits: job.job_concurrency_limits.clone(),
            narrowing: only.narrowing.clone(),
            ..member.clone()
        };
        return Ok((transaction, run));
    }
    let selection: BTreeSet<String> = named
        .iter()
        .flat_map(|job| job.selection.iter().cloned())
        .collect();
    let jobs: Vec<&str> = named.iter().map(|job| job.job.as_str()).collect();
    let job: JobDefinition = serde_json::from_value(json!({
        "description": format!("{ADHOC_GROUP_LABEL} · {}", jobs.join(" + ")),
        "selection": selection,
    }))
    .map_err(|error| ControlError::Invalid(format!("ad hoc group: {error}")))?;
    let declaration = JobGroupDefinition {
        job,
        jobs: named
            .iter()
            .map(|job| (job.job.clone(), job.waits.clone()))
            .collect(),
        wait_reasons: BTreeMap::new(),
        dependency_failure: BTreeMap::new(),
        start_by: BTreeMap::new(),
        not_before: BTreeMap::new(),
        not_waited_for: BTreeMap::new(),
        pin_version: true,
    };
    let frozen: BTreeMap<&str, &RunRequest> = members
        .iter()
        .map(|(job, member)| (job.as_str(), member))
        .collect();
    let group = AdhocGroup {
        declaration,
        members: named
            .iter()
            .map(|job| {
                let member = adhoc_member(job, frozen.get(job.job.as_str()).copied());
                (job.job.clone(), member)
            })
            .collect(),
    };
    let run = RunRequest {
        kind: RunKind::JobGroup,
        job_key: None,
        selection,
        write_set: BTreeSet::new(),
        job_concurrency_limits: BTreeMap::new(),
        narrowing: None,
        jobs: BTreeMap::new(),
        job_settings: BTreeMap::new(),
        adhoc_group: Some(Box::new(group)),
        ..together.clone()
    };
    Ok((transaction, run))
}

/// The member `job` runs as: its nodes and narrowing, with the jobs and build-wide settings its own build, `frozen`, pins.
fn adhoc_member(job: &NamedJob, frozen: Option<&RunRequest>) -> AdhocMember {
    AdhocMember {
        selection: job.selection.clone(),
        narrowing: job.narrowing.clone(),
        jobs: frozen.map(|member| member.jobs.clone()).unwrap_or_default(),
        job_settings: frozen
            .map(|member| member.job_settings.clone())
            .unwrap_or_default(),
    }
}
