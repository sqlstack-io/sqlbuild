//! A person's plans while a group runs, as a location answers them: it checks in every 30 seconds, polls for work every few seconds when idle, reports progress on a claimed plan and posts its document, and the person reads each plan until it is answered.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::future::OptionFuture;
use serde_json::json;
use uuid::Uuid;

use crate::credentials::models::AuditContext;
use crate::platform::main::person_reads::read_person_plan::read_person_plan;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWork, LocationWorkClaim, LocationWorkClient,
    LocationWorkOutcome, LocationWorkPoll, LocationWorkProgress, LocationWorkResult,
    LocationWorkScope,
};
use crate::runs::main::requests::request_person_plan::request_person_plan;
use crate::runs::models::PlanRequest;
use crate::runs::tests::load_gate_test_types::PlansAnswered;
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::store::models::ControlStore;

/// The target the person plans on.
const TARGET: &str = "development";
/// How long an idle location waits between polls for work, as `sqb location serve` does.
const IDLE_POLL: Duration = Duration::from_secs(2);
/// How often the location checks in, on its own timer as `sqb location serve` does.
const CHECK_IN: Duration = Duration::from_secs(30);
/// How long the location takes to plan one command.
const PLAN_WORK: Duration = Duration::from_millis(200);
/// How often the person reads whether their plan is answered.
const PLAN_READ: Duration = Duration::from_millis(100);
/// How long the person waits for one plan before giving up on it.
const PLAN_WAIT: Duration = Duration::from_secs(60);

/// `person` plans each of `commands` in turn on `location`, `every` apart, while `client`'s location answers them on a session of its own; how many were answered and served, and the slowest from request to answer.
pub(crate) async fn plan_while_running(
    (store, client): (ControlStore, LocationWorkClient),
    (context, person, location): (AuditContext, Uuid, Uuid),
    (commands, every): (Vec<Vec<String>>, Duration),
) -> Result<PlansAnswered, String> {
    let poll = LocationWorkPoll {
        session_id: Uuid::now_v7(),
        target: TARGET.into(),
        scope: LocationWorkScope::All,
        held: Vec::new(),
    };
    client
        .report_health(&check_in(&poll))
        .await
        .map_err(|error| format!("register the planning location's session: {error}"))?;
    let stop = Arc::new(AtomicBool::new(false));
    let serving = tokio::spawn(serve_plans(client, poll, stop.clone()));
    let asked = plan_each(&store, (&context, person, location), (commands, every)).await;
    stop.store(true, Ordering::SeqCst);
    let served = serving
        .await
        .map_err(|error| format!("join the planning location: {error}"))?;
    let (answered, slowest_ms) = asked?;
    Ok(PlansAnswered {
        answered,
        served: served?,
        slowest_ms,
    })
}

/// The location's loop until `stop`: poll, answer a claimed plan, and wait `IDLE_POLL` when there was none; how many plans it answered.
async fn serve_plans(
    client: LocationWorkClient,
    poll: LocationWorkPoll,
    stop: Arc<AtomicBool>,
) -> Result<u64, String> {
    let mut served = 0;
    let mut checked_in = Instant::now();
    for _ in 0_u64.. {
        let false = stop.load(Ordering::SeqCst) else {
            break;
        };
        let report = check_in(&poll);
        let checks_in = checked_in.elapsed() >= CHECK_IN;
        OptionFuture::from(checks_in.then(|| client.report_health(&report)))
            .await
            .transpose()
            .map_err(|error| format!("the planning location's check-in: {error}"))?;
        let refreshed = checks_in.then(Instant::now);
        checked_in = refreshed.unwrap_or(checked_in);
        let claim = client
            .poll(&poll)
            .await
            .map_err(|error| format!("the planning location's poll: {error}"))?;
        let answered = OptionFuture::from(claim.map(|claim| answer_plan(&client, claim)))
            .await
            .transpose()?
            .is_some();
        served += u64::from(answered);
        OptionFuture::from((!answered).then(|| tokio::time::sleep(IDLE_POLL))).await;
    }
    Ok(served)
}

/// Report progress on the claimed plan, plan it, and post a document listing the models it selects.
async fn answer_plan(client: &LocationWorkClient, claim: LocationWorkClaim) -> Result<(), String> {
    let LocationWork::Plan { selection, .. } = &claim.request.work else {
        return Err(format!(
            "the planning location claimed other work: {:?}",
            claim.request.work
        ));
    };
    let request_id = claim.request.request_id;
    client
        .progress(
            request_id,
            &LocationWorkProgress {
                claim_id: claim.claim_id,
                session_id: claim.session_id,
                step: "planning".into(),
            },
        )
        .await
        .map_err(|error| format!("progress on plan {request_id}: {error}"))?;
    tokio::time::sleep(PLAN_WORK).await;
    let models: Vec<serde_json::Value> = selection
        .iter()
        .map(|key| json!({"unique_id": key, "action": "build"}))
        .collect();
    client
        .complete(
            request_id,
            &LocationWorkResult {
                claim_id: claim.claim_id,
                session_id: claim.session_id,
                outcome: LocationWorkOutcome::Plan {
                    document: json!({ "models": models }),
                    diffs: std::collections::BTreeMap::new(),
                },
            },
        )
        .await
        .map_err(|error| format!("answer plan {request_id}: {error}"))?;
    Ok(())
}

/// Each command planned in turn, `every` apart, waiting for its answer: how many were answered, and the slowest in milliseconds.
async fn plan_each(
    store: &ControlStore,
    (context, person, location): (&AuditContext, Uuid, Uuid),
    (commands, every): (Vec<Vec<String>>, Duration),
) -> Result<(u64, u64), String> {
    let mut slowest_ms = 0;
    let mut answered = 0;
    for command in commands {
        tokio::time::sleep(every).await;
        let asked = Instant::now();
        let accepted = request_person_plan(
            store,
            (context, person, &ExactKeyPlanner),
            (
                location,
                TARGET,
                &PlanRequest {
                    request_id: Uuid::now_v7(),
                    command: command.clone(),
                    fresh: false,
                    job: None,
                },
            ),
        )
        .await
        .map_err(|error| format!("plan {command:?}: {error}"))?;
        plan_answered(store, (context, person, location), accepted.request_id).await?;
        slowest_ms = slowest_ms.max(u64::try_from(asked.elapsed().as_millis()).unwrap_or(u64::MAX));
        answered += 1;
    }
    Ok((answered, slowest_ms))
}

/// Wait until the plan `request_id` is answered with a document that lists its models, reading it every `PLAN_READ` for up to `PLAN_WAIT`.
async fn plan_answered(
    store: &ControlStore,
    (context, person, location): (&AuditContext, Uuid, Uuid),
    request_id: Uuid,
) -> Result<(), String> {
    for _ in 0..PLAN_WAIT.as_millis() / PLAN_READ.as_millis() {
        let record = read_person_plan(store, (context, person), (location, TARGET, request_id))
            .await
            .map_err(|error| format!("read plan {request_id}: {error}"))?;
        let Some(result) = record.and_then(|record| record.result_json) else {
            tokio::time::sleep(PLAN_READ).await;
            continue;
        };
        let LocationWorkOutcome::Plan { document, .. } = result.outcome else {
            return Err(format!(
                "plan {request_id} ended without a plan: {:?}",
                result.outcome
            ));
        };
        let true = document.get("models").is_some() else {
            return Err(format!("plan {request_id} failed: {document}"));
        };
        return Ok(());
    }
    Err(format!(
        "plan {request_id} wasn't answered within {} s",
        PLAN_WAIT.as_secs()
    ))
}

/// The location's check-in on its session.
fn check_in(poll: &LocationWorkPoll) -> LocationHealthReport {
    LocationHealthReport {
        event_id: Uuid::now_v7(),
        session_id: poll.session_id,
        target: poll.target.clone(),
        health: LocationHealth::Heartbeat {},
    }
}
