//! Terminal projections carry the durable finish cursor; a retried member fires on its final attempt.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::constants::SUPERSEDED_CHILD;
use crate::runs::main::listings::run_root_causes::run_root_causes;
use crate::runs::models::{RunKind, RunNarrowing, RunOutcome};
use crate::sensors::_helpers::events::conditions::{page_clause, run_url};
use crate::sensors::constants::{
    CHECK_KEY_PREFIXES, CHECK_ROW_KIND, EVENT_PAGE_SIZE, EXECUTION_NODE_BATCH_SIZE,
};
use crate::sensors::models::{
    Direction, EventScope, RunScope, RunWatch, Scanned, ScopedRequest, SensorEvent,
    TerminalSensorRun,
};
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

pub(crate) async fn scan_run_events(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (direction, limit): (Direction, usize),
    RunWatch {
        job_key,
        kinds,
        executed_successfully,
        scopes,
    }: RunWatch<'_>,
) -> Result<(ControlTransaction, Scanned), ControlError> {
    let (clause, position) = page_clause(direction, "r.last_event_storage_id", 4);
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT r.run_id,r.status,r.last_event_storage_id,r.kind FROM sqb_runs r \
         WHERE r.location_id=$1 AND r.target=$2 AND r.job_key=$3 \
         AND r.status IN ('success','warn','failed','cancelled','skipped','blocked') AND NOT {SUPERSEDED_CHILD} \
         AND {clause} LIMIT {EVENT_PAGE_SIZE}"),
        vec![
            Parameter::Id(scope.location_id),
            Parameter::Text(scope.target.into()),
            Parameter::Text(job_key.into()),
            position,
        ],
    )
    .await?;
    let mut scanned = Scanned {
        full: rows.len() >= EVENT_PAGE_SIZE,
        ..Scanned::default()
    };
    let groups: Vec<Uuid> = rows
        .iter()
        .filter(|row| row["kind"].as_str() == Some(RunKind::JobGroup.as_str()))
        .map(|row| serde_json::from_value(row["run_id"].clone()))
        .collect::<Result<_, _>>()
        .map_err(|error| ControlError::Invalid(format!("run ID: {error}")))?;
    let runs: Vec<TerminalSensorRun> =
        rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
    let (mut transaction, run_scopes) = group_scopes(transaction, &groups).await?;
    let mut eligible: BTreeSet<Uuid> = runs
        .iter()
        .map(|run| run.run_id)
        .filter(|run_id| watched_scope(scopes, run_scopes.get(run_id).copied()))
        .collect();
    if let Some(nodes) = executed_successfully {
        (transaction, eligible) = matching_executions(transaction, eligible, nodes).await?;
    }
    for run in runs {
        scanned.last = Some(run.last_event_storage_id);
        if eligible.contains(&run.run_id) && kinds.iter().any(|kind| kind.matches(run.status)) {
            let event;
            let run_scope = run_scopes.get(&run.run_id).copied().unwrap_or_default();
            (transaction, event) =
                run_event(transaction, scope, (job_key, &run, run_scope)).await?;
            scanned.events.push(event);
            if scanned.events.len() >= limit {
                break;
            }
        }
    }
    Ok((transaction, scanned))
}

/// The terminal event of one run of the sensor's job, or why the sensor's condition doesn't match it.
pub(crate) async fn run_event_for(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    run_id: Uuid,
    RunWatch {
        job_key,
        kinds,
        executed_successfully,
        scopes,
    }: RunWatch<'_>,
) -> Result<(ControlTransaction, Result<SensorEvent, String>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT r.run_id,r.status,r.last_event_storage_id,r.job_key,r.kind FROM sqb_runs r \
         WHERE r.run_id=$1 AND r.location_id=$2 AND r.target=$3",
        vec![
            Parameter::Id(run_id),
            Parameter::Id(scope.location_id),
            Parameter::Text(scope.target.into()),
        ],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((
            transaction,
            Err(format!(
                "run {run_id} is not a run of target {}",
                scope.target
            )),
        ));
    };
    if row["job_key"].as_str() != Some(job_key) {
        return Ok((
            transaction,
            Err(format!(
                "run {run_id} is a run of {}, but the sensor watches {job_key}",
                row["job_key"].as_str().unwrap_or("an ad-hoc command")
            )),
        ));
    }
    let Ok(run) = decode_row::<TerminalSensorRun>(row.clone()) else {
        return Ok((
            transaction,
            Err(format!(
                "run {run_id} hasn't finished; it is {}",
                row["status"].as_str().unwrap_or("unknown")
            )),
        ));
    };
    if !kinds.iter().any(|kind| kind.matches(run.status)) {
        let watched: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
        return Ok((
            transaction,
            Err(format!(
                "run {run_id} ended {}, which the sensor's kinds ({}) don't match",
                run.status.as_str(),
                watched.join(", ")
            )),
        ));
    }
    let groups: Vec<Uuid> = Vec::from_iter(
        (row["kind"].as_str() == Some(RunKind::JobGroup.as_str())).then_some(run_id),
    );
    let (mut transaction, run_scopes) = group_scopes(transaction, &groups).await?;
    let run_scope: Option<RunScope> = run_scopes.get(&run_id).copied();
    if !watched_scope(scopes, run_scope) {
        let watched: Vec<&str> = scopes.map_or_else(
            || vec![RunScope::Full.as_str(), RunScope::RerunOfFailures.as_str()],
            |scopes| scopes.iter().map(|scope| scope.as_str()).collect(),
        );
        return Ok((
            transaction,
            Err(format!(
                "run {run_id} has scope {}, which the sensor's scopes ({}) don't include",
                run_scope.unwrap_or_default().as_str(),
                watched.join(", ")
            )),
        ));
    }
    if let Some(nodes) = executed_successfully {
        let eligible;
        (transaction, eligible) =
            matching_executions(transaction, BTreeSet::from([run_id]), nodes).await?;
        if eligible.is_empty() {
            return Ok((
                transaction,
                Err(format!(
                    "run {run_id} didn't run and succeed every node the sensor's executed_successfully names"
                )),
            ));
        }
    }
    let (transaction, event) = run_event(
        transaction,
        scope,
        (job_key, &run, run_scope.unwrap_or_default()),
    )
    .await?;
    Ok((transaction, Ok(event)))
}

/// The run's outcome with its error and the nodes and checks that failed, its group members' included.
async fn run_event(
    transaction: ControlTransaction,
    scope: EventScope<'_>,
    (job_key, run, run_scope): (&str, &TerminalSensorRun, RunScope),
) -> Result<(ControlTransaction, SensorEvent), ControlError> {
    let (transaction, reasons) = query(
        transaction,
        "SELECT status_reason, COALESCE(ended_at, queued_at) AS occurred_at FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run.run_id)],
    )
    .await?;
    let reason = reasons.first();
    let error = reason
        .and_then(|row| row["status_reason"].as_str())
        .filter(|_| run.status != RunOutcome::Success)
        .map(str::to_owned);
    let occurred_at = match reason {
        Some(row) => serde_json::from_value(row["occurred_at"].clone())
            .map_err(|error| ControlError::Invalid(format!("run end time: {error}")))?,
        None => transaction.now,
    };
    let order = transaction.byte_order("n.node_key");
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT n.node_key, n.kind FROM sqb_run_nodes n WHERE n.status='failed' \
             AND (n.run_id=$1 OR n.run_id IN (SELECT c.run_id FROM sqb_runs c WHERE c.parent_run_id=$1)) \
             GROUP BY n.node_key, n.kind ORDER BY {order}"
        ),
        vec![Parameter::Id(run.run_id)],
    )
    .await?;
    let failed = |checks: bool| -> Vec<String> {
        let mut keys: Vec<String> = rows
            .iter()
            .filter(|row| {
                let check = row["kind"] == CHECK_ROW_KIND
                    || is_check_key(row["node_key"].as_str().unwrap_or_default());
                check == checks
            })
            .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
            .collect();
        keys.dedup();
        keys
    };
    let (transaction, causes) = run_root_causes(transaction, run.run_id).await?;
    Ok((
        transaction,
        SensorEvent::Run {
            id: format!("run:{}", run.run_id),
            occurred_at,
            job: job_key.into(),
            run_id: run.run_id,
            status: run.status,
            error,
            failed_nodes: failed(false),
            failed_checks: failed(true),
            target: scope.target.into(),
            url: run_url(scope.origin, run.run_id),
            root_failures: causes.root_failures,
            failed_node_count: causes.failed_node_count,
            skipped_node_count: causes.skipped_node_count,
            upstream_skipped_node_count: causes.upstream_skipped_node_count,
            scope: run_scope,
        },
    ))
}

/// Whether a run of `run_scope`, set for a group's run only, wakes a sensor watching `scopes`: a run of a job always does, and without `scopes` a full run or a rerun of what a run didn't finish.
fn watched_scope(scopes: Option<&BTreeSet<RunScope>>, run_scope: Option<RunScope>) -> bool {
    let Some(run_scope) = run_scope else {
        return true;
    };
    scopes.map_or(run_scope != RunScope::Filtered, |scopes| {
        scopes.contains(&run_scope)
    })
}

/// What part of its group each of the group runs `run_ids` ran, read from the filter it was requested with and the run it reruns.
async fn group_scopes(
    transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, RunScope>), ControlError> {
    if run_ids.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT run_id, request_json FROM sqb_runs WHERE run_id IN ({})",
            Parameter::placeholders(1..=run_ids.len())
        ),
        run_ids.iter().copied().map(Parameter::Id).collect(),
    )
    .await?;
    let mut scopes: BTreeMap<Uuid, RunScope> = BTreeMap::new();
    for row in rows {
        let run_id: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(format!("run ID: {error}")))?;
        let request: ScopedRequest = serde_json::from_value(row["request_json"].clone())
            .map_err(|error| ControlError::Invalid(format!("stored run request: {error}")))?;
        let run_scope = match (request.narrowing, request.rerun_of_run_id) {
            (None, Some(_)) => RunScope::RerunOfFailures,
            (None, None) => RunScope::Full,
            (Some(narrowing), Some(_)) if reruns_failures(&narrowing) => RunScope::RerunOfFailures,
            (Some(_), _) => RunScope::Filtered,
        };
        scopes.insert(run_id, run_scope);
    }
    Ok((transaction, scopes))
}

/// Whether a group run's filter is the one its run page's "Rerun what didn't succeed + downstream" writes: `failed:<run>+,run:<run>`.
fn reruns_failures(narrowing: &RunNarrowing) -> bool {
    let ([only], true) = (narrowing.select.as_slice(), narrowing.exclude.is_empty()) else {
        return false;
    };
    only.split_once(',').is_some_and(|(failed, run)| {
        failed
            .strip_prefix("failed:")
            .and_then(|failed| failed.strip_suffix('+'))
            .is_some_and(|id| run.strip_prefix("run:") == Some(id))
    })
}

/// Each chunk narrows the previous matches; a member's node qualifies from any attempt in its group run.
async fn matching_executions(
    mut transaction: ControlTransaction,
    mut eligible: BTreeSet<Uuid>,
    nodes: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeSet<Uuid>), ControlError> {
    let nodes: Vec<&String> = nodes.iter().collect();
    for chunk in nodes.chunks(EXECUTION_NODE_BATCH_SIZE) {
        if eligible.is_empty() {
            break;
        }
        let mut parameters: Vec<Parameter> = eligible.iter().copied().map(Parameter::Id).collect();
        let run_parameters = Parameter::placeholders(1..=parameters.len());
        let node_parameters = (parameters.len() + 1..=parameters.len() + chunk.len())
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(",");
        parameters.extend(chunk.iter().map(|key| Parameter::Text((*key).to_string())));
        let rows;
        (transaction, rows) = query(transaction, &format!(
            "SELECT r.run_id,r.status,r.last_event_storage_id FROM sqb_runs r \
             WHERE r.run_id IN ({run_parameters}) AND (\
             (SELECT COUNT(*) FROM sqb_run_nodes n WHERE n.run_id=r.run_id AND n.kind='node' \
              AND n.node_key IN ({node_parameters}) AND n.status='success' AND n.ended_at IS NOT NULL \
              AND ((r.kind<>'group' AND n.started_at IS NOT NULL) OR \
                   (r.kind='group' AND EXISTS(SELECT 1 FROM sqb_runs c \
                    JOIN sqb_run_nodes cn ON cn.run_id=c.run_id AND cn.node_key=n.node_key AND cn.kind='node' \
                    WHERE c.parent_run_id=r.run_id AND c.location_id=r.location_id AND c.target=r.target \
                    AND cn.status='success' AND cn.started_at IS NOT NULL AND cn.ended_at IS NOT NULL))))={count} \
             OR (r.parent_run_id IS NOT NULL AND \
              (SELECT COUNT(DISTINCT an.node_key) FROM sqb_runs a JOIN sqb_run_nodes an ON an.run_id=a.run_id AND an.kind='node' \
               WHERE a.parent_run_id=r.parent_run_id AND a.job_key=r.job_key AND an.node_key IN ({node_parameters}) \
               AND an.status='success' AND an.started_at IS NOT NULL AND an.ended_at IS NOT NULL)={count}))",
            count = chunk.len()), parameters).await?;
        let matches: Vec<TerminalSensorRun> =
            rows.into_iter().map(decode_row).collect::<Result<_, _>>()?;
        eligible = matches.into_iter().map(|run| run.run_id).collect();
    }
    Ok((transaction, eligible))
}

/// Whether `key` names a check, audit or SQL test, which a run records as a node when it selects it.
fn is_check_key(key: &str) -> bool {
    CHECK_KEY_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
}
