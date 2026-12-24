//! People read a target's health only with view on every current node, like its listings; the server decides its verdict, its sync's state and its failed deploy.

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::_helpers::health::failed_deploy::failed_deploy;
use crate::platform::_helpers::health::failing_syncs::target_sync;
use crate::platform::_helpers::health::pool_cap_warnings::{
    pool_cap_observation, pool_cap_warnings,
};
use crate::platform::_helpers::health::problems::location_problems;
use crate::platform::_helpers::health::recent_health::recent_health;
use crate::platform::_helpers::health::release_refusal::release_refusal;
use crate::platform::models::{
    FailedDeploy, LocationHealthObservation, LocationState, LocationVerdict, PersonLocationHealth,
    TestedAt,
};
use crate::runs::models::RunLogRetention;
use crate::runs::models::{RunWork, SqlRunHost};
use crate::snapshots::main::reads::read_current_record::read_current_record;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::current_jobs::current_jobs;
use dagnet_server::declarations::models::JobRecord;
use dagnet_server::declarations::models::ServerPoolCaps;
use dagnet_server::platform::constants::LOCATION_RETENTION_DAYS;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// The target's state and its newest observations for this target only, newest first, with this server's pool-cap warning on the current snapshot.
pub async fn read_person_location_health(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    (default_role, caps, retention): (DefaultRole, &ServerPoolCaps, RunLogRetention),
) -> Result<PersonLocationHealth, ControlError> {
    let (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let now = transaction.now;
    let (transaction, observations) = recent_health(transaction, location_id, Some(target)).await?;
    let state = LocationState::of(&observations, (target, now));
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let (transaction, warehouse_sync) =
        target_sync(transaction, &observations, (location_id, target)).await?;
    let (transaction, tested_at) = tested_at(
        transaction,
        (location_id, target),
        snapshot.as_ref().map(|snapshot| snapshot.published_at),
    )
    .await?;
    let (transaction, problems) =
        location_problems(transaction, Some((location_id, target)), retention).await?;
    let verdict = LocationVerdict::of(
        (
            state,
            snapshot.as_ref().map(|snapshot| snapshot.published_at),
        ),
        (&warehouse_sync, tested_at),
        &problems.facts(),
    );
    let (transaction, release_refusal) =
        release_refusal(transaction, (location_id, target)).await?;
    let (transaction, jobs) =
        current_jobs::<SqlRunHost>(transaction, (location_id, target), caps).await?;
    commit(transaction).await?;
    let (observations, failed_deploy) = current_snapshot_findings(observations, snapshot, &jobs);
    Ok(PersonLocationHealth {
        state,
        verdict,
        warehouse_sync,
        observations,
        release_refusal,
        failed_deploy,
    })
}

/// `observations` with this server's pool-cap warning on `snapshot`, and the failed deploy since it.
fn current_snapshot_findings(
    mut observations: Vec<LocationHealthObservation>,
    snapshot: Option<SnapshotRecord>,
    jobs: &[JobRecord<RunWork>],
) -> (Vec<LocationHealthObservation>, Option<FailedDeploy>) {
    let failed = failed_deploy(
        &observations,
        snapshot.as_ref().map(|snapshot| snapshot.published_at),
    );
    if let Some(warning) =
        snapshot.and_then(|snapshot| pool_cap_observation(&snapshot, pool_cap_warnings(jobs)))
    {
        observations.push(warning);
        observations.sort_by_key(|observation| std::cmp::Reverse(observation.received_at));
    }
    (observations, failed)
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
