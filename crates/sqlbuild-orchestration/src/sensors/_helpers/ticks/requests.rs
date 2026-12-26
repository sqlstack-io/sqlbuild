//! A sensor run key gates queue publication within the cursor/outcome transaction.

use uuid::Uuid;

use crate::declarations::main::jobs::published_job::published_job;
use crate::runs::main::requests::frozen_job_request::frozen_job_request;
use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::JobRunRequest;
use crate::sensors::types::SensorEvaluationRequest;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::declarations::models::Overlap;
use dagnet_server::runs::models::RunOrigin;
use dagnet_server::scheduler::main::active_job_run::active_job_run;
use dagnet_server::sensors::models::{RequestedRun, SensorRequests, SkippedRequest};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The first requested job or group the evaluated snapshot doesn't publish, so the tick queues nothing.
async fn unknown_job(
    mut transaction: ControlTransaction,
    evaluation: &SensorEvaluationRequest,
    runs: &[RequestedRun],
) -> Result<(ControlTransaction, Option<String>), ControlError> {
    for run in runs {
        let job;
        (transaction, job) = published_job(
            transaction,
            (evaluation.location_id, &evaluation.target, &run.job),
        )
        .await?;
        if job.is_none_or(|job| job.snapshot_id != evaluation.snapshot_id) {
            return Ok((transaction, Some(run.job.clone())));
        }
    }
    Ok((transaction, None))
}

/// Queue the run for its key once, or record it skipped while a run of a `skip` job is active.
async fn queue_sensor_run(
    transaction: ControlTransaction,
    evaluation: &SensorEvaluationRequest,
    run: &RequestedRun,
    mut requests: SensorRequests,
) -> Result<(ControlTransaction, SensorRequests), ControlError> {
    let (run_key, job_key) = (run.run_key.as_str(), run.job.as_str());
    let (transaction, rows) = query(
        transaction,
        "SELECT run_id FROM sqb_run_requests WHERE trigger_id=$1 AND job_key=$2 AND run_key=$3",
        vec![
            Parameter::Id(evaluation.trigger_id),
            Parameter::Text(job_key.into()),
            Parameter::Text(run_key.into()),
        ],
    )
    .await?;
    if let Some(row) = rows.into_iter().next() {
        requests.run_ids.push(
            serde_json::from_value(row["run_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?,
        );
        return Ok((transaction, requests));
    }
    let (transaction, overlap) = job_overlap(transaction, evaluation, job_key).await?;
    let (transaction, active) = if overlap.is_queue() {
        (transaction, None)
    } else {
        active_job_run(
            transaction,
            (evaluation.location_id, &evaluation.target, job_key),
        )
        .await?
    };
    if let Some(active_run_id) = active {
        requests.skipped.push(SkippedRequest {
            run_key: run_key.into(),
            active_run_id,
        });
        return Ok((transaction, requests));
    }
    let run_id = Uuid::new_v5(
        &evaluation.trigger_id,
        format!("{job_key}\u{0}{run_key}").as_bytes(),
    );
    let context = AuditContext {
        actor: "system:sensor".into(),
        granting_role: "system:scheduler".into(),
        request_id: evaluation.evaluation_id,
        ip_address: None,
    };
    let authored = JobRunRequest {
        run_id,
        location_id: evaluation.location_id,
        target: evaluation.target.clone(),
        job_key: job_key.into(),
        reason: format!("Requested by sensor {}", evaluation.sensor),
        priority: 0,
        window: None,
        full_refresh: false,
        select: Vec::new(),
        exclude: Vec::new(),
    };
    let (transaction, mut frozen) =
        frozen_job_request(transaction, (&context, None), &authored).await?;
    if frozen.snapshot_id != evaluation.snapshot_id {
        return Err(ControlError::Fenced(None));
    }
    frozen.origin = RunOrigin::Sensor;
    frozen.trigger_id = Some(evaluation.trigger_id);
    let transaction = queue_run(transaction, &frozen).await?;
    let (transaction, _) = query(transaction,
        "INSERT INTO sqb_run_requests (trigger_id,job_key,run_key,evaluation_id,run_id) VALUES ($1,$2,$3,$4,$5)",
        vec![Parameter::Id(evaluation.trigger_id), Parameter::Text(job_key.into()), Parameter::Text(run_key.into()), Parameter::Id(evaluation.evaluation_id), Parameter::Id(run_id)]).await?;
    requests.run_ids.push(run_id);
    Ok((transaction, requests))
}

/// The overlap the requested job declares in the evaluated snapshot, which the target currently publishes.
async fn job_overlap(
    transaction: ControlTransaction,
    evaluation: &SensorEvaluationRequest,
    job_key: &str,
) -> Result<(ControlTransaction, Overlap), ControlError> {
    let (transaction, job) = published_job(
        transaction,
        (evaluation.location_id, &evaluation.target, job_key),
    )
    .await?;
    Ok((
        transaction,
        job.filter(|job| job.snapshot_id == evaluation.snapshot_id)
            .map_or(Overlap::Queue, |job| job.definition_json.overlap),
    ))
}

impl dagnet_server::sensors::types::SensorRuns for crate::sensors::models::SensorDefinition {
    async fn unknown_job(
        transaction: ControlTransaction,
        evaluation: &SensorEvaluationRequest,
        runs: &[RequestedRun],
    ) -> Result<(ControlTransaction, Option<String>), ControlError> {
        unknown_job(transaction, evaluation, runs).await
    }
    async fn queue_run(
        transaction: ControlTransaction,
        evaluation: &SensorEvaluationRequest,
        run: &RequestedRun,
        requests: SensorRequests,
    ) -> Result<(ControlTransaction, SensorRequests), ControlError> {
        queue_sensor_run(transaction, evaluation, run, requests).await
    }
}
