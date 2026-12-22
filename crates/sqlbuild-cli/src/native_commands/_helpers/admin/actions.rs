use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::scheduler::models::TriggerChangeRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

use crate::native_commands::_helpers::admin::requests::{
    confirm_stopped, override_trigger, queue_job_run, queue_rerun, read_request,
    request_cancellation, request_check,
};
use crate::native_commands::types::AdminDone;
use chrono::{DateTime, Utc};
use dagnet_commands::admin::models::ControlRequest;
use dagnet_commands::argv::main::text::text;
use dagnet_commands::argv::main::texts::texts;
use dagnet_commands::argv::models::Namespace;
use sqlbuild_orchestration::platform::models::{LocationWork, LocationWorkRequest};
use sqlbuild_orchestration::runs::models::{JobRunRequest, RunWindow};

pub(crate) async fn perform(
    store: &ControlStore,
    context: &AuditContext,
    action: ControlRequest<JobRunRequest, LocationWorkRequest>,
) -> Result<AdminDone, ControlError> {
    match action {
        ControlRequest::RequestJobRun(request) => queue_job_run(store, context, request).await,
        ControlRequest::Rerun(request) => queue_rerun(store, context, request).await,
        ControlRequest::RequestLocationWork(request) => {
            request_check(store, context, request).await
        }
        ControlRequest::LocationWork(request_id) => read_request(store, request_id).await,
        ControlRequest::CancelRun {
            event_id,
            run_id,
            reason,
            force,
        } => request_cancellation(store, context, (event_id, run_id, reason), force).await,
        ControlRequest::ConfirmStopped { run_id, reason } => {
            confirm_stopped(store, context, (run_id, reason)).await
        }
        ControlRequest::ChangeTrigger {
            event_id,
            trigger_id,
            change,
            reason,
        } => {
            let request = TriggerChangeRequest {
                event_id,
                trigger_id,
                actor: context.actor.clone(),
                reason,
                change,
            };
            override_trigger(store, context, request).await
        }
    }
}

pub(crate) fn job_request(
    namespace: &Namespace,
    (event_id, id): (Uuid, Uuid),
    (target, job_key): (String, String),
    (reason, priority): (String, i64),
) -> Result<JobRunRequest, ControlError> {
    let window = match (
        text(namespace, "admin_start_cursor_ts"),
        text(namespace, "admin_end_cursor_ts"),
        text(namespace, "admin_start_cursor_int"),
        text(namespace, "admin_end_cursor_int"),
    ) {
        (None, None, None, None) => None,
        (Some(start), Some(end), None, None) => Some(RunWindow::Timestamp {
            start: DateTime::parse_from_rfc3339(&start)
                .map_err(|_| {
                    ControlError::Invalid(
                        "backfill start must be an RFC3339 timestamp with timezone".into(),
                    )
                })?
                .with_timezone(&Utc),
            end: DateTime::parse_from_rfc3339(&end)
                .map_err(|_| {
                    ControlError::Invalid(
                        "backfill end must be an RFC3339 timestamp with timezone".into(),
                    )
                })?
                .with_timezone(&Utc),
        }),
        (None, None, Some(start), Some(end)) => Some(RunWindow::Integer {
            start: start.parse().map_err(|_| {
                ControlError::Invalid("backfill start must be a signed 64-bit integer".into())
            })?,
            end: end.parse().map_err(|_| {
                ControlError::Invalid("backfill end must be a signed 64-bit integer".into())
            })?,
        }),
        _ => {
            return Err(ControlError::Invalid(
                "backfill requires both start and end of exactly one cursor type".into(),
            ));
        }
    };
    Ok(JobRunRequest {
        run_id: event_id,
        location_id: id,
        target,
        job_key,
        reason,
        priority,
        window,
        full_refresh: false,
        select: texts(namespace, "admin_select").unwrap_or_default(),
        exclude: texts(namespace, "admin_exclude").unwrap_or_default(),
    })
}
pub(crate) fn check_request(
    (request_id, id): (Uuid, Uuid),
    target: String,
    reason: String,
) -> LocationWorkRequest {
    LocationWorkRequest {
        request_id,
        location_id: id,
        target,
        reason,
        work: LocationWork::CheckConnection {},
    }
}
