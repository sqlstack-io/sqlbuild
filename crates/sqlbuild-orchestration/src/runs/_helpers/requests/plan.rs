//! A plan is frozen like an ad-hoc build but queued as location work, so it never becomes a run.

use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::platform::constants::{LOCATION_SILENCE_SECONDS, PLAN_EXPIRY_SECONDS, PLAN_QUEUE_LIMIT};
use crate::platform::main::health::load_failure_refusal::load_failure_refusal;
use crate::platform::main::work::enqueue_location_work::enqueue_location_work;
use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::main::work::replace_plans::replace_plans;
use crate::platform::models::{LocationWork, LocationWorkRequest};
use crate::platform::types::StoredLocationWork;
use crate::runs::_helpers::requests::group_plan::FrozenPlan;
use crate::runs::_helpers::requests::group_plan::frozen_plan;
use crate::runs::constants::{LOAD_VERB, PLAN_IGNORED_SETTING, PLAN_REASON, VARS_SETTING};
use crate::runs::models::RunCommand;
use crate::runs::models::{PlanAccepted, PlanRequest};
use crate::runs::types::CommandPlanner;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::platform::main::work::read_location_work::read_location_work;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Needs view on every current node, run.vars for variables, and for a clone or janitor its launch permission; a refused command, a silent location or a full queue queues nothing; the requester's unfinished plan of the same command answers instead, and a new plan replaces their unfinished plan of another command.
pub(in crate::runs) async fn request_plan_in(
    transaction: ControlTransaction,
    (context, principal_id, planner): (&AuditContext, Uuid, &dyn CommandPlanner),
    (location_id, target, request): (Uuid, &str, &PlanRequest),
) -> Result<(ControlTransaction, PlanAccepted), ControlError> {
    let (transaction, context) = authorize_listing::<crate::authorization::models::Action>(
        transaction,
        (context, principal_id),
        (location_id, target),
        DefaultRole::None,
    )
    .await?;
    let (transaction, previous) =
        read_location_work::<StoredLocationWork>(transaction, request.request_id).await?;
    if let Some(previous) = previous {
        let same = previous.record.requested_by == context.actor
            && previous.record.request_json.location_id == location_id
            && previous.record.request_json.target == target
            && matches!(&previous.record.request_json.work,
                    LocationWork::Plan { command, fresh, live, job, .. }
                        if *command == request.command && *fresh == request.fresh
                            && *live == request.live && *job == request.job);
        if !same {
            return Err(ControlError::Invalid(
                "location work ID already has different content or actor".into(),
            ));
        }
        return Ok((
            transaction,
            PlanAccepted {
                applied: false,
                request_id: request.request_id,
            },
        ));
    }
    let (transaction, frozen) = frozen_plan(
        transaction,
        (&context, planner),
        (location_id, target, request),
    )
    .await?;
    let FrozenPlan {
        verb,
        request: frozen,
        members,
    } = frozen;
    if !matches!(
        frozen.command,
        RunCommand::Build | RunCommand::Clone | RunCommand::Janitor
    ) || verb == LOAD_VERB
    {
        return Err(ControlError::Invalid(format!(
            "a plan previews a build, a clone or a janitor; sqb {verb} cannot be planned"
        )));
    }
    if request.live && frozen.command == RunCommand::Build {
        return Err(ControlError::Invalid(
            "a build's plan always reads the synced copy; only a clone's or a janitor's plan can be checked live".into(),
        ));
    }
    let command_action = match frozen.command {
        RunCommand::Clone => Some(Action::RunClone),
        RunCommand::Janitor => Some(Action::RunJanitor),
        _ => None,
    };
    let actions = frozen
        .settings
        .contains_key(VARS_SETTING)
        .then_some(Action::RunVars)
        .into_iter()
        .chain(command_action);
    let nodes: std::collections::BTreeSet<String> =
        frozen.selection.union(&frozen.write_set).cloned().collect();
    let mut context = context;
    let mut transaction = transaction;
    for action in actions {
        let scope = PermissionScope {
            action,
            location_id: Some(location_id),
            target: Some(target.to_owned()),
            nodes: nodes.clone(),
        };
        (transaction, context) = authorize_person(
            transaction,
            (&context, principal_id),
            &scope,
            DefaultRole::None,
        )
        .await?;
    }
    let (transaction, _) = fail_stalled_work(transaction, Some((location_id, target))).await?;
    let (transaction, unfinished) =
        unfinished_plans(transaction, (location_id, target, &context.actor)).await?;
    if let Some((followed, _)) = unfinished
        .iter()
        .find(|(stored, current)| *current && follows(stored, request))
    {
        let request_id = followed.record.request_json.request_id;
        let now = transaction.now;
        let (transaction, _) = query(
            transaction,
            "UPDATE {prefix}location_work SET last_polled_at=$2, left_at=NULL WHERE request_id=$1",
            vec![Parameter::Id(request_id), Parameter::Time(now)],
        )
        .await?;
        return Ok((
            transaction,
            PlanAccepted {
                applied: false,
                request_id,
            },
        ));
    }
    let now = transaction.now;
    let (transaction, rows) = query(transaction,
            "SELECT \
             (SELECT COUNT(*) FROM {prefix}location_instances i WHERE i.location_id=$1 AND i.target=$2 AND i.last_seen_at>=$3) AS live, \
             (SELECT COUNT(*) FROM {prefix}location_work w WHERE w.location_id=$1 AND w.target=$2 \
              AND w.completed_at IS NULL AND w.expires_at>$4 AND w.request_json->'work'->>'kind'='plan') AS queued",
            vec![Parameter::Id(location_id), Parameter::Text(target.to_owned()),
                Parameter::Time(now - Duration::seconds(LOCATION_SILENCE_SECONDS)), Parameter::Time(now)]).await?;
    let count = |name: &str| rows.first().and_then(|row| row[name].as_i64()).unwrap_or(0);
    if count("live") == 0 {
        return Err(ControlError::Invalid(format!(
            "no sqb location-worker serve has reported for {target} in the last {LOCATION_SILENCE_SECONDS} seconds; start it and plan again"
        )));
    }
    let (transaction, refusal) = load_failure_refusal(transaction, (location_id, target)).await?;
    if let Some(refusal) = refusal {
        return Err(ControlError::Invalid(refusal));
    }
    if count("queued") - unfinished.len() as i64 >= PLAN_QUEUE_LIMIT {
        return Err(ControlError::Invalid(format!(
            "{PLAN_QUEUE_LIMIT} plans are already waiting for this target; try again shortly"
        )));
    }
    let work = LocationWorkRequest {
        request_id: request.request_id,
        location_id,
        target: target.to_owned(),
        reason: PLAN_REASON.into(),
        work: LocationWork::Plan {
            command: request.command.clone(),
            selection: frozen.selection,
            given: frozen.settings.keys().cloned().collect(),
            settings: frozen
                .settings
                .into_iter()
                .filter(|(name, _)| name != PLAN_IGNORED_SETTING)
                .collect(),
            fresh: request.fresh,
            jobs: frozen.jobs,
            members,
            previews: frozen.command,
            live: request.live,
            job: request.job.clone(),
        },
    };
    let replaced: Vec<&StoredLocationWork> = unfinished.iter().map(|(stored, _)| stored).collect();
    let transaction = replace_plans(
        transaction,
        &replaced,
        json!({"command": request.command, "job": request.job}),
    )
    .await?;
    let transaction = enqueue_location_work(
        transaction,
        &context,
        &work,
        Duration::seconds(PLAN_EXPIRY_SECONDS),
    )
    .await?;
    Ok((
        transaction,
        PlanAccepted {
            applied: true,
            request_id: request.request_id,
        },
    ))
}

/// The plans `actor` asked for on the target that have neither finished nor expired, each with whether it was frozen on the target's current publication.
async fn unfinished_plans(
    transaction: ControlTransaction,
    (location_id, target, actor): (Uuid, &str, &str),
) -> Result<(ControlTransaction, Vec<(StoredLocationWork, bool)>), ControlError> {
    let now = transaction.now;
    let (mut transaction, rows) = query(
        transaction,
        "SELECT w.request_id, CASE WHEN w.snapshot_id=c.snapshot_id THEN 1 ELSE 0 END AS current \
         FROM {prefix}location_work w LEFT JOIN {prefix}current_snapshots c \
         ON c.location_id=w.location_id AND c.target=w.target \
         WHERE w.location_id=$1 AND w.target=$2 AND w.completed_at IS NULL AND w.expires_at>$3 \
         AND w.request_json->'work'->>'kind'='plan' AND w.requested_by=$4 \
         ORDER BY w.requested_at, w.request_id",
        vec![
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Time(now),
            Parameter::Text(actor.to_owned()),
        ],
    )
    .await?;
    let mut plans = Vec::with_capacity(rows.len());
    for row in rows {
        let request_id: Uuid = serde_json::from_value(row["request_id"].clone())
            .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))?;
        let stored;
        (transaction, stored) =
            read_location_work::<StoredLocationWork>(transaction, request_id).await?;
        let current = row["current"].as_i64() == Some(1);
        plans.extend(stored.map(|stored| (stored, current)));
    }
    Ok((transaction, plans))
}

/// Whether the unfinished plan already answers `request`: the same command or job run, read live if the request asks for that, and planned again if it asks for that.
fn follows(stored: &StoredLocationWork, request: &PlanRequest) -> bool {
    matches!(&stored.record.request_json.work,
        LocationWork::Plan { command, fresh, live, job, .. }
            if *command == request.command && *job == request.job && *live == request.live
                && (*fresh || !request.fresh))
}

/// The unfinished plan `request_id` on the target, by request and session, when the person `credentials` names asked for it and may still list the target; anyone else's plan reads as none.
pub(crate) async fn own_unfinished_plan(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<(ControlTransaction, Option<(Uuid, Option<Uuid>)>), ControlError> {
    let (transaction, context) = authorize_listing::<crate::authorization::models::Action>(
        transaction,
        credentials,
        (location_id, target),
        DefaultRole::None,
    )
    .await?;
    let (transaction, rows) = query(
        transaction,
        "SELECT w.session_id FROM {prefix}location_work w WHERE w.request_id=$1 AND w.location_id=$2 \
         AND w.target=$3 AND w.requested_by=$4 AND w.completed_at IS NULL \
         AND w.request_json->'work'->>'kind'='plan'",
        vec![
            Parameter::Id(request_id),
            Parameter::Id(location_id),
            Parameter::Text(target.to_owned()),
            Parameter::Text(context.actor.clone()),
        ],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok((transaction, None));
    };
    let session_id: Option<Uuid> = serde_json::from_value(row["session_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))?;
    Ok((transaction, Some((request_id, session_id))))
}
