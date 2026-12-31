//! SQLBuild as the host of the server's problems and target health: its reports, states and facts, and the problems only it finds, such as failing syncs, sinks and Recall delivery.

use std::collections::BTreeSet;

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::_helpers::health::failing_sinks::{failing_sinks, sink_reports};
use crate::platform::_helpers::health::failing_syncs::{failing_sync, stalled_sync, target_sync};
use crate::platform::_helpers::health::recall_backlogs::{recall_backlogs, recall_losses};
use crate::platform::_helpers::health::sync_completions::sync_completed_at;
use crate::platform::constants::LOCATION_SINK_KIND;
use crate::platform::models::{
    DeployRules, DiscoveryHealth, LocationFact, LocationHealth, LocationHealthReport,
    LocationState, SqlProblems, SqlTargetHealth, TestedAt, WarehouseSyncState,
};
use crate::runs::models::SqlRunHost;
use dagnet_server::discovered_sets::models::DiscoveredSetStatus;
use dagnet_server::location_health::models::{
    FailedDeploy, JobConcurrencyCapWarning, Observation, ReportPhase,
};
use dagnet_server::location_health::types::LocationReport;
use dagnet_server::platform::constants::LOCATION_RETENTION_DAYS;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_server::problems::types::{
    HostHealth, HostProblems, Observed, ProblemHost, ProblemScope, TargetReading,
};
use dagnet_server::recall_delivery::constants::RECALL_DELIVERY_KIND;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The fact a degraded location reports, which carries no text of its own.
const CONNECTION_FAILED: &str = "the warehouse connection check after its last load failed";

impl LocationReport for LocationHealthReport {
    type DeployExtra = DeployRules;
    const UNSTATED_KINDS: &'static [&'static str] = &[LOCATION_SINK_KIND, RECALL_DELIVERY_KIND];
    fn target(&self) -> &str {
        &self.target
    }
    fn session_id(&self) -> Uuid {
        self.session_id
    }
    fn phase(&self) -> ReportPhase {
        match self.health {
            LocationHealth::Heartbeat {} => ReportPhase::CheckIn,
            LocationHealth::CompileFailed { .. } | LocationHealth::Connection { .. } => {
                ReportPhase::LoadOutcome
            }
            LocationHealth::Publishing { .. } => ReportPhase::Publishing,
            _ => ReportPhase::Other,
        }
    }
    fn failed_deploy(&self, attempted_at: DateTime<Utc>) -> Option<FailedDeploy<DeployRules>> {
        let LocationHealth::CompileFailed {
            rules,
            error,
            git_revision,
            image_id,
            ..
        } = &self.health
        else {
            return None;
        };
        Some(FailedDeploy {
            git_revision: git_revision.clone(),
            image_id: image_id.clone(),
            attempted_at,
            error: error.clone(),
            host: DeployRules {
                rules: rules.clone(),
            },
        })
    }
    fn job_concurrency_limit_capped(
        snapshot: &SnapshotRecord,
        jobs: Vec<JobConcurrencyCapWarning>,
    ) -> Self {
        Self {
            event_id: snapshot.snapshot_id,
            session_id: Uuid::nil(),
            target: snapshot.target.clone(),
            health: LocationHealth::JobConcurrencyLimitCapped {
                generation: snapshot.generation,
                jobs,
            },
        }
    }
}

impl HostProblems<LocationFact> for SqlProblems {
    fn targets(&self) -> BTreeSet<(Uuid, String)> {
        self.failing_syncs
            .iter()
            .map(|sync| (sync.location_id, sync.target.clone()))
            .chain(
                self.stalled_syncs
                    .iter()
                    .map(|sync| (sync.location_id, sync.target.clone())),
            )
            .chain(
                self.failing_sinks
                    .iter()
                    .map(|sink| (sink.location_id, sink.target.clone())),
            )
            .chain(
                self.recall_backlogs
                    .iter()
                    .map(|backlog| (backlog.location_id, backlog.target.clone())),
            )
            .chain(
                self.recall_losses
                    .iter()
                    .map(|loss| (loss.location_id, loss.target.clone())),
            )
            .collect()
    }
    fn retain(&mut self, listed: &BTreeSet<(Uuid, String)>) {
        let shown =
            |location_id: Uuid, target: &String| listed.contains(&(location_id, target.clone()));
        self.failing_syncs
            .retain(|sync| shown(sync.location_id, &sync.target));
        self.stalled_syncs
            .retain(|sync| shown(sync.location_id, &sync.target));
        self.failing_sinks
            .retain(|sink| shown(sink.location_id, &sink.target));
        self.recall_backlogs
            .retain(|backlog| shown(backlog.location_id, &backlog.target));
        self.recall_losses
            .retain(|loss| shown(loss.location_id, &loss.target));
    }
    fn facts(&self) -> Vec<LocationFact> {
        let backlog = |fact: LocationFact| {
            self.recall_backlogs
                .iter()
                .any(|backlog| backlog.fact == fact)
        };
        [
            (!self.failing_syncs.is_empty(), LocationFact::SyncFailing),
            (!self.stalled_syncs.is_empty(), LocationFact::SyncStalled),
            (!self.failing_sinks.is_empty(), LocationFact::SinkFailing),
            (
                backlog(LocationFact::RecallPruneSoon),
                LocationFact::RecallPruneSoon,
            ),
            (!self.recall_losses.is_empty(), LocationFact::RecallRunsLost),
            (
                backlog(LocationFact::RecallBacklog),
                LocationFact::RecallBacklog,
            ),
        ]
        .into_iter()
        .filter_map(|(open, fact)| open.then_some(fact))
        .collect()
    }
}

impl ProblemHost for SqlRunHost {
    type Report = LocationHealthReport;
    type State = LocationState;
    type Fact = LocationFact;
    type Problems = SqlProblems;
    type Health = SqlTargetHealth;

    fn state(
        observations: &[Observation<LocationHealthReport>],
        at: (&str, DateTime<Utc>),
    ) -> LocationState {
        LocationState::of(observations, at)
    }

    fn fact_of(state: LocationState, published: bool) -> LocationFact {
        LocationFact::of_state(state, published)
    }

    fn failure(
        observations: &[Observation<LocationHealthReport>],
        state: LocationState,
    ) -> Option<(DateTime<Utc>, Option<String>)> {
        observations.iter().find_map(|observation| {
            let at = observation.received_at;
            match (&observation.report.health, state) {
                (LocationHealth::CompileFailed { error, .. }, LocationState::FallingBack) => {
                    Some((at, error.clone()))
                }
                (
                    LocationHealth::ChangePlanFailed { reason, .. },
                    LocationState::ChangePlanFailed,
                ) => Some((at, Some(reason.clone()))),
                (LocationHealth::Discovery { sets, .. }, LocationState::DiscoveryFailed) => {
                    Some((at, Some(failed_sets(sets)?)))
                }
                (LocationHealth::Connection { healthy: false, .. }, LocationState::Degraded) => {
                    Some((at, Some(CONNECTION_FAILED.to_owned())))
                }
                _ => None,
            }
        })
    }

    async fn derived_observations(
        transaction: ControlTransaction,
        scope: (Uuid, &str),
    ) -> Result<Observed<LocationHealthReport>, ControlError> {
        failed_change_plan(transaction, scope).await
    }

    async fn problems(
        &self,
        transaction: ControlTransaction,
        (scope, live): ProblemScope<'_, LocationHealthReport>,
    ) -> Result<(ControlTransaction, SqlProblems), ControlError> {
        let now = transaction.now;
        let within = |location_id: Uuid, target: &str| {
            scope.is_none_or(|(scoped, scoped_target)| {
                scoped == location_id && scoped_target == target
            })
        };
        let (mut transaction, sinks) = sink_reports(transaction).await?;
        let backlogs;
        (transaction, backlogs) = recall_backlogs(transaction, self.run_logs).await?;
        let losses;
        (transaction, losses) = recall_losses(transaction).await?;
        let mut problems = SqlProblems {
            failing_sinks: failing_sinks(&sinks)
                .into_iter()
                .filter(|sink| within(sink.location_id, &sink.target))
                .collect(),
            recall_backlogs: backlogs
                .into_iter()
                .filter(|backlog| within(backlog.location_id, &backlog.target))
                .collect(),
            recall_losses: losses
                .into_iter()
                .filter(|loss| within(loss.location_id, &loss.target))
                .collect(),
            ..SqlProblems::default()
        };
        for live_target in live {
            let place = (
                live_target.location_id,
                live_target.location_name.as_str(),
                live_target.target.as_str(),
            );
            if !within(place.0, place.2) {
                continue;
            }
            if let Some(mut sync) = failing_sync(&live_target.observations, place) {
                if sync.last_success_at.is_none() {
                    (transaction, sync.last_success_at) =
                        sync_completed_at(transaction, (place.0, place.2)).await?;
                }
                problems.failing_syncs.push(sync);
            }
            problems
                .stalled_syncs
                .extend(stalled_sync(&live_target.observations, place, now));
        }
        Ok((transaction, problems))
    }

    async fn target_health(
        &self,
        transaction: ControlTransaction,
        (scope, observations, published_at): TargetReading<'_, LocationHealthReport>,
    ) -> Result<HostHealth<Self>, ControlError> {
        let (transaction, warehouse_sync) = target_sync(transaction, observations, scope).await?;
        let (transaction, tested_at) = tested_at(transaction, scope, published_at).await?;
        let facts = target_facts(&warehouse_sync, (tested_at, published_at));
        Ok((transaction, (SqlTargetHealth { warehouse_sync }, facts)))
    }
}

/// The facts a target's sync and connection checks open: a failing or stalled sync, and no connection check since the version it runs was published.
#[must_use]
pub(crate) fn target_facts(
    sync: &WarehouseSyncState,
    (tested_at, published_at): (Option<DateTime<Utc>>, Option<DateTime<Utc>>),
) -> Vec<LocationFact> {
    let stalled = sync.running.as_ref().is_some_and(|running| running.stalled);
    let untested = tested_at.is_none_or(|tested| published_at.is_some_and(|at| tested < at));
    [
        sync.failing.then_some(LocationFact::SyncFailing),
        stalled.then_some(LocationFact::SyncStalled),
        untested.then_some(LocationFact::NotTested),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// `name: error` of each failed set, joined; `None` when none failed.
fn failed_sets(sets: &[DiscoveryHealth]) -> Option<String> {
    let mut failed: Vec<String> = Vec::new();
    for set in sets {
        if set.status != DiscoveredSetStatus::Failed {
            continue;
        }
        failed.push(match &set.error {
            Some(error) => format!("{}: {error}", set.name),
            None => set.name.clone(),
        });
    }
    (!failed.is_empty()).then(|| failed.join("; "))
}

/// The location's plan of what changed on the current snapshot, as health when it failed: the server derives it, so the history's bound never drops it.
async fn failed_change_plan(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<Observed<LocationHealthReport>, ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT b.generation, b.reported_at, b.report_json->>'failing' AS failing FROM sqb_changed_builds b \
         JOIN sqb_current_snapshots c ON c.location_id=b.location_id AND c.target=b.target \
         JOIN sqb_snapshots s ON s.snapshot_id=c.snapshot_id \
         WHERE b.location_id=$1 AND b.target=$2 AND s.generation=b.generation",
        vec![Parameter::Id(location_id), Parameter::Text(target.to_owned())],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((transaction, Vec::new()));
    };
    let (Some(reason), Some(generation)) = (row["failing"].as_str(), row["generation"].as_i64())
    else {
        return Ok((transaction, Vec::new()));
    };
    let received_at = serde_json::from_value(row["reported_at"].clone())
        .map_err(|error| ControlError::Invalid(format!("stored changed build: {error}")))?;
    Ok((
        transaction,
        vec![Observation {
            received_at,
            report: LocationHealthReport {
                event_id: Uuid::nil(),
                session_id: Uuid::nil(),
                target: target.to_owned(),
                health: LocationHealth::ChangePlanFailed {
                    generation,
                    reason: reason.to_owned(),
                },
            },
        }],
    ))
}

/// When the target last checked its warehouse connection; a version published before the retention window, whose check was pruned, counts as tested at its publish.
async fn tested_at(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    published_at: Option<DateTime<Utc>>,
) -> Result<(ControlTransaction, Option<DateTime<Utc>>), ControlError> {
    let today = transaction.now.date_naive();
    let days: Vec<Parameter> = (0..=LOCATION_RETENTION_DAYS)
        .map(|day| {
            Parameter::Text(format!(
                "location/{location_id}/{}",
                today - TimeDelta::days(day)
            ))
        })
        .collect();
    let count = days.len();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT MAX(occurred_at) AS tested_at FROM recall_events WHERE invocation_id IN ({}) \
             AND event_type='location_health' AND payload->'report'->>'target'=${} \
             AND payload->'report'->'health'->>'kind'='connection'",
            Parameter::placeholders(1..=count),
            count + 1
        ),
        days.into_iter()
            .chain([Parameter::Text(target.to_owned())])
            .collect(),
    )
    .await?;
    let tested: Option<TestedAt> = rows.into_iter().next().map(decode_row).transpose()?;
    let pruned =
        published_at.filter(|at| transaction.now - *at > TimeDelta::days(LOCATION_RETENTION_DAYS));
    Ok((
        transaction,
        tested.and_then(|tested| tested.tested_at).or(pruned),
    ))
}
