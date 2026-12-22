use crate::admin::_helpers::options::{admin_reason, trigger_change};
use crate::admin::models::{ControlAdmin, ControlRequest};
use crate::argv::main::flag::flag;
use crate::argv::main::text::text;
use crate::argv::models::{Namespace, Value};
use dagnet_server::runs::models::RerunRequest;
use dagnet_store::store::errors::ControlError;
use uuid::Uuid;

pub(crate) fn control_request<J, W>(
    namespace: &Namespace,
    (action, id): (Option<&str>, Uuid),
    job: impl FnOnce(
        &Namespace,
        (Uuid, Uuid),
        (String, String),
        (String, i64),
    ) -> Result<J, ControlError>,
    check: impl FnOnce((Uuid, Uuid), String, String) -> W,
) -> Result<ControlAdmin<J, W>, ControlError> {
    match action {
        Some("location-work") => Ok(ControlAdmin::Request(ControlRequest::LocationWork(id))),
        Some("confirm-stopped") => Ok(ControlAdmin::Request(ControlRequest::ConfirmStopped {
            run_id: id,
            reason: admin_reason(namespace)?,
        })),
        Some("check-location") => {
            let request_id =
                Uuid::parse_str(&text(namespace, "admin_event_id").unwrap_or_default())
                    .map_err(|_| ControlError::Invalid("--request-id must be a UUID".into()))?;
            let target = text(namespace, "admin_target").unwrap_or_default();
            let reason = text(namespace, "admin_reason").unwrap_or_default();
            if target.trim().is_empty() || reason.trim().is_empty() {
                return Err(ControlError::Invalid(
                    "target and reason must not be blank".into(),
                ));
            }
            Ok(ControlAdmin::Request(ControlRequest::RequestLocationWork(
                check((request_id, id), target, reason),
            )))
        }
        Some("change-trigger" | "cancel-run" | "request-run" | "rerun-run") => {
            let identity_option = if matches!(action, Some("request-run" | "rerun-run")) {
                "--run-id"
            } else {
                "--event-id"
            };
            let event_id = Uuid::parse_str(&text(namespace, "admin_event_id").unwrap_or_default())
                .map_err(|_| ControlError::Invalid(format!("{identity_option} must be a UUID")))?;
            let reason = admin_reason(namespace)?;
            if matches!(action, Some("request-run" | "rerun-run")) {
                let priority = match namespace.get("admin_priority") {
                    Some(Value::Int(value)) => value.parse::<i64>().map_err(|_| {
                        ControlError::Invalid("--priority must fit a signed 64-bit integer".into())
                    })?,
                    _ => 0,
                };
                if action == Some("rerun-run") {
                    return Ok(ControlAdmin::Request(ControlRequest::Rerun(RerunRequest {
                        run_id: event_id,
                        source_run_id: id,
                        from_failure: flag(namespace, "admin_from_failure"),
                        reason,
                        priority,
                        nodes: Vec::new(),
                    })));
                }
                let target = text(namespace, "admin_target").unwrap_or_default();
                let job_key = text(namespace, "admin_job").unwrap_or_default();
                if target.trim().is_empty() || job_key.trim().is_empty() {
                    return Err(ControlError::Invalid(
                        "target and job must not be blank".into(),
                    ));
                }
                return Ok(ControlAdmin::Request(ControlRequest::RequestJobRun(job(
                    namespace,
                    (event_id, id),
                    (target, job_key),
                    (reason, priority),
                )?)));
            }
            if action == Some("cancel-run") {
                return Ok(ControlAdmin::Request(ControlRequest::CancelRun {
                    event_id,
                    run_id: id,
                    reason,
                    force: flag(namespace, "admin_force"),
                }));
            }
            let change = trigger_change(namespace)?;
            Ok(ControlAdmin::Request(ControlRequest::ChangeTrigger {
                event_id,
                trigger_id: id,
                change,
                reason,
            }))
        }
        _ => Err(ControlError::Invalid(
            "an administration command is required".into(),
        )),
    }
}
