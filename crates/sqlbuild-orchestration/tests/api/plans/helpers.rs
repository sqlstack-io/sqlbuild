//! People, requests and counts the plan contract builds on.

use std::collections::BTreeMap;

use crate::platform::models::LocationWorkScope;
use futures_util::future::OptionFuture;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::test_types::{PollSetup, PollStart, PolledSetup};
use crate::authorization::main::roles::assign_builtin_role::assign_builtin_role;
use crate::credentials::main::identities::create_principal::create_principal;
use crate::credentials::main::sessions::set_password::set_password;
use crate::credentials::models::{
    AuditContext, BuiltinRole, PasswordAuthority, RoleAssignmentRequest,
};
use crate::platform::main::health::report_location_health::report_location_health;
use crate::platform::main::work::claim_location_work::claim_location_work;
use crate::platform::main::work::complete_location_work::complete_location_work;
use crate::platform::main::work::report_work_progress::report_work_progress;
use crate::platform::main::work::request_location_work::request_location_work;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWork, LocationWorkClaim, LocationWorkOutcome,
    LocationWorkPoll, LocationWorkProgress, LocationWorkRequest, LocationWorkResult,
};
use crate::runs::main::requests::request_person_plan::request_person_plan;
use crate::runs::models::PlanRequest;
use crate::runs::tests::helpers::{json_column, rows};
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::scheduler::tests::contracts::helpers::execute_with;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};
use crate::store::tests::clock_helpers::set_database_clock;
use futures_util::future::BoxFuture;

pub(crate) fn plan_request(tokens: &[&str]) -> PlanRequest {
    PlanRequest {
        request_id: Uuid::now_v7(),
        command: tokens.iter().map(|token| (*token).to_owned()).collect(),
        fresh: false,
        job: None,
    }
}

/// Request a plan on the `development` target as `person`.
pub(crate) async fn ask(
    store: &ControlStore,
    (context, person): (&AuditContext, Uuid),
    location: Uuid,
    request: &PlanRequest,
) -> Result<bool, ControlError> {
    Ok(request_person_plan(
        store,
        (context, person, &ExactKeyPlanner),
        (location, "development", request),
    )
    .await?
    .applied)
}

/// Plans of `build products` by `count` more viewers of the location's `development` target, each viewer with their plan's request ID, oldest first, so its queue holds that many more plans.
pub(crate) async fn queue_plans(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    location: Uuid,
    count: i64,
) -> Vec<(Uuid, Uuid)> {
    let mut queued = Vec::new();
    for index in 0..count {
        let viewer = create_principal(store, context, &format!("orders-queued-{index}"))
            .await
            .expect("person");
        assign_builtin_role(
            store,
            (context, admin),
            &RoleAssignmentRequest {
                principal_id: viewer,
                role: BuiltinRole::Viewer.into(),
                location_id: Some(location),
                target: Some("development".into()),
                revoke: false,
            },
        )
        .await
        .expect("assign");
        let request = plan_request(&["build", "products"]);
        ask(store, (context, viewer), location, &request)
            .await
            .expect("queue has room");
        queued.push((viewer, request.request_id));
    }
    queued
}

/// A principal with a password and, when given, a built-in role on the location's `development` target.
pub(crate) async fn person(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    (name, location): (&str, Uuid),
    roles: &[BuiltinRole],
) -> Uuid {
    let person = create_principal(store, context, name)
        .await
        .expect("person");
    set_password(
        store,
        context,
        PasswordAuthority::Operator(person),
        "orders-password-2026",
    )
    .await
    .expect("password");
    for role in roles {
        assign_builtin_role(
            store,
            (context, admin),
            &RoleAssignmentRequest {
                principal_id: person,
                role: (*role).into(),
                location_id: Some(location),
                target: Some("development".into()),
                revoke: false,
            },
        )
        .await
        .expect("assign");
    }
    person
}

pub(crate) async fn register_instance(store: &ControlStore, location: Uuid) -> LocationWorkPoll {
    let poll = LocationWorkPoll {
        session_id: Uuid::now_v7(),
        target: "development".into(),
        scope: LocationWorkScope::All,
        held: Vec::new(),
    };
    report_location_health(
        store,
        location,
        &LocationHealthReport {
            event_id: Uuid::now_v7(),
            session_id: poll.session_id,
            target: poll.target.clone(),
            health: LocationHealth::Heartbeat {},
        },
    )
    .await
    .expect("register instance");
    poll
}

/// Run and run-node rows together; a plan must add none.
pub(crate) async fn run_rows(store: &ControlStore) -> i64 {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT (SELECT COUNT(*) FROM sqb_runs) + (SELECT COUNT(*) FROM sqb_run_nodes) AS n",
        Vec::new(),
    )
    .await
    .expect("count");
    commit(transaction).await.expect("commit");
    rows[0]["n"].as_i64().expect("count")
}

/// The location's claim on its next work when it `claims`, else none.
pub(crate) async fn claim_when(
    store: &ControlStore,
    location: Uuid,
    (poll, claims): (&LocationWorkPoll, bool),
) -> Option<LocationWorkClaim> {
    OptionFuture::from(claims.then(|| claim_location_work(store, location, poll)))
        .await
        .transpose()
        .expect("claim")
        .flatten()
}

/// Step the database clock every 5 seconds over `seconds` from `start`: the person waiting on the plan reads it each step, as their page does, the location reports `progress` up to `progress_until`, and its instance checks in every 30 seconds up to `check_ins_until`.
pub(crate) async fn drive_location(
    store: &ControlStore,
    (location, request_id, start): (Uuid, Uuid, chrono::DateTime<chrono::Utc>),
    (poll, progress): (&LocationWorkPoll, Option<&LocationWorkProgress>),
    (progress_until, check_ins_until, seconds): (
        Option<i64>,
        Option<i64>,
        std::ops::RangeInclusive<i64>,
    ),
) {
    for second in seconds.step_by(5) {
        let now = start + chrono::TimeDelta::seconds(second);
        set_database_clock(now);
        execute_with(
            store,
            "UPDATE sqb_location_work SET last_polled_at=$2 WHERE request_id=$1",
            vec![Parameter::Id(request_id), Parameter::Time(now)],
        )
        .await;
        let reporting: Option<&LocationWorkProgress> =
            progress.filter(|_| progress_until.is_some_and(|until| second <= until));
        let reported = OptionFuture::from(
            reporting.map(|progress| report_work_progress(store, (location, request_id), progress)),
        )
        .await;
        assert!(
            reported.is_none_or(|reported| reported.ok() == Some(true)),
            "progress at {second}s is recorded"
        );
        let check_in = LocationHealthReport {
            event_id: Uuid::now_v7(),
            session_id: poll.session_id,
            target: poll.target.clone(),
            health: LocationHealth::Heartbeat {},
        };
        let checks_in: bool =
            second % 30 == 0 && second > 0 && check_ins_until.is_some_and(|until| second <= until);
        OptionFuture::from(checks_in.then(|| report_location_health(store, location, &check_in)))
            .await
            .transpose()
            .expect("check in");
    }
}

/// Whether a late result and late progress on `claim` are both fenced; `None` without a claim.
pub(crate) async fn late_reports_fenced(
    store: &ControlStore,
    (location, request_id): (Uuid, Uuid),
    (claim, progress): (Option<&LocationWorkClaim>, Option<&LocationWorkProgress>),
) -> Option<bool> {
    let (claim, progress) = claim.zip(progress)?;
    let late = LocationWorkResult {
        claim_id: claim.claim_id,
        session_id: progress.session_id,
        outcome: LocationWorkOutcome::Plan {
            document: serde_json::json!({"items": []}),
            diffs: std::collections::BTreeMap::new(),
        },
    };
    let result = complete_location_work(store, (location, request_id), &late).await;
    let ping = report_work_progress(store, (location, request_id), progress).await;
    Some(
        matches!(result, Err(ControlError::Fenced(_)))
            && matches!(ping, Err(ControlError::Fenced(_))),
    )
}

/// The error message of a finished plan; `None` while it waits.
pub(crate) fn plan_failure(outcome: Option<&LocationWorkOutcome>) -> Option<String> {
    let outcome: serde_json::Value = serde_json::to_value(outcome?).ok()?;
    outcome
        .pointer("/document/error/message")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// When the last long writer hold ended, as recorded in the store.
pub(crate) async fn writer_hold_end(store: &ControlStore) -> Option<chrono::DateTime<chrono::Utc>> {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT ended_at FROM sqb_writer_holds WHERE singleton=1",
        Vec::new(),
    )
    .await
    .expect("read the hold");
    commit(transaction).await.expect("commit");
    rows.first()
        .and_then(|row| row["ended_at"].as_str())
        .and_then(|ended_at| chrono::DateTime::parse_from_rfc3339(ended_at).ok())
        .map(|ended_at| ended_at.to_utc())
}

pub(crate) fn owner_context() -> AuditContext {
    AuditContext {
        actor: "control-store-owner".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    }
}

/// The plan's error code, `null` while unfinished, and whether its requester has left its page.
pub(crate) async fn plan_state(store: &ControlStore, request_id: Uuid) -> (Value, bool) {
    let found = rows(
        store,
        "SELECT result_json, left_at FROM sqb_location_work WHERE request_id=$1",
        vec![Parameter::Id(request_id)],
    )
    .await;
    let row = found.first().expect("the plan");
    (
        json_column(&row["result_json"])["outcome"]["document"]["error"]["code"].clone(),
        !row["left_at"].is_null(),
    )
}

/// A plan state as `plan_state` reads it, from its expected error code and whether its requester left.
pub(crate) fn expected_state((code, left): (Option<&str>, bool)) -> (Value, bool) {
    (json!(code), left)
}

/// What waits at the location's `development` target before one of its instances polls, as `setup` builds it, with another instance of the location registered: the poll to run, and the request ID of each piece of work waiting, with its kind, `plan` or `check`.
pub(crate) async fn poll_setup(
    store: &ControlStore,
    queued_by: (&AuditContext, Uuid),
    location: Uuid,
    setup: &PollSetup,
) -> PolledSetup {
    let poll = register_instance(store, location).await;
    let other = register_instance(store, location).await;
    setup(PollStart {
        store,
        queued_by,
        location,
        poll,
        other,
    })
    .await
}

fn poll_setup_of<F>(build: F) -> PollSetup
where
    F: for<'a> Fn(PollStart<'a>) -> BoxFuture<'a, PolledSetup> + Send + Sync + 'static,
{
    Box::new(build)
}

fn seconds_ago(seconds: i64) -> Parameter {
    Parameter::Time(chrono::Utc::now() - chrono::TimeDelta::seconds(seconds))
}

async fn queued_check(start: &PollStart<'_>) -> Uuid {
    let check = LocationWorkRequest {
        request_id: Uuid::now_v7(),
        location_id: start.location,
        target: start.poll.target.clone(),
        reason: "Check orders connectivity".into(),
        work: LocationWork::CheckConnection {},
    };
    request_location_work(start.store, (start.queued_by.0, None), &check)
        .await
        .expect("queue the check");
    check.request_id
}

async fn queued_plan(start: &PollStart<'_>) -> Uuid {
    queue_plans(start.store, start.queued_by, start.location, 1).await[0].1
}

/// Nothing waits.
pub(crate) fn nothing_waits() -> PollSetup {
    poll_setup_of(|start| Box::pin(async move { (start.poll, BTreeMap::new()) }))
}

/// A connection check whose deadline passed a second ago.
pub(crate) fn expired_check() -> PollSetup {
    poll_setup_of(|start| {
        Box::pin(async move {
            let check = queued_check(&start).await;
            execute_with(
                start.store,
                "UPDATE sqb_location_work SET expires_at=$2 WHERE request_id=$1",
                vec![Parameter::Id(check), seconds_ago(1)],
            )
            .await;
            (start.poll, BTreeMap::from([(check, "check")]))
        })
    })
}

/// A connection check the other instance took, whose lease ended a second ago.
pub(crate) fn check_with_expired_lease() -> PollSetup {
    poll_setup_of(|start| {
        Box::pin(async move {
            let check = queued_check(&start).await;
            claim_location_work(start.store, start.location, &start.other)
                .await
                .expect("claim")
                .expect("the other instance takes the check");
            execute_with(
                start.store,
                "UPDATE sqb_location_work SET claimed_until=$2 WHERE request_id=$1",
                vec![Parameter::Id(check), seconds_ago(1)],
            )
            .await;
            (start.poll, BTreeMap::from([(check, "check")]))
        })
    })
}

/// A plan one of the polling instance's plan slots took, which the polling slot holds.
pub(crate) fn held_plan() -> PollSetup {
    poll_setup_of(|start| {
        Box::pin(async move {
            let plan = queued_plan(&start).await;
            let slot = LocationWorkPoll {
                scope: LocationWorkScope::Plans,
                ..start.poll
            };
            claim_location_work(start.store, start.location, &slot)
                .await
                .expect("claim")
                .expect("one slot takes the plan");
            (
                LocationWorkPoll {
                    held: vec![plan],
                    ..slot
                },
                BTreeMap::from([(plan, "plan")]),
            )
        })
    })
}

/// A plan the other instance took and never reported on, that instance last seen `seen_seconds_ago`.
pub(crate) fn other_instances_plan(seen_seconds_ago: i64) -> PollSetup {
    poll_setup_of(move |start| {
        Box::pin(async move {
            let plan = queued_plan(&start).await;
            claim_location_work(start.store, start.location, &start.other)
                .await
                .expect("claim")
                .expect("the other instance takes the plan");
            execute_with(
                start.store,
                "UPDATE sqb_location_instances SET last_seen_at=$2 WHERE instance_id=$1",
                vec![
                    Parameter::Id(start.other.session_id),
                    seconds_ago(seen_seconds_ago),
                ],
            )
            .await;
            (start.poll, BTreeMap::from([(plan, "plan")]))
        })
    })
}

/// A plan asked for 100 seconds ago and last read `read_seconds_ago`, whose requester left its page `left_seconds_ago` if they did, polled by the work loop, which takes no plans.
pub(crate) fn waiting_plan(read_seconds_ago: i64, left_seconds_ago: Option<i64>) -> PollSetup {
    poll_setup_of(move |start| {
        Box::pin(async move {
            let plan = queued_plan(&start).await;
            execute_with(
                start.store,
                "UPDATE sqb_location_work SET requested_at=$2, last_polled_at=$3, left_at=$4 WHERE request_id=$1",
                vec![
                    Parameter::Id(plan),
                    seconds_ago(100),
                    seconds_ago(read_seconds_ago),
                    Parameter::OptionalTime(left_seconds_ago.map(|seconds| {
                        chrono::Utc::now() - chrono::TimeDelta::seconds(seconds)
                    })),
                ],
            )
            .await;
            (
                LocationWorkPoll {
                    scope: LocationWorkScope::Work,
                    ..start.poll
                },
                BTreeMap::from([(plan, "plan")]),
            )
        })
    })
}
