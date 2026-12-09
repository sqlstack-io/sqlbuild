//! Verify the baseline publication before any run overrides or warehouse mutation.

use uuid::Uuid;

use crate::runs::models::{RunChange, RunOutcome, RunReasonCode};
use crate::snapshots::main::publication::verify_execution::verify_execution;
use crate::snapshots::models::SnapshotInput;
use crate::store::errors::ControlError;
use crate::worker::_helpers::control_grace::control_grace;
use crate::worker::_helpers::heartbeat::start_session;
use crate::worker::constants::{REFUSAL_ATTEMPTS, REFUSAL_RETRY_DELAY, STORE_BUSY_STATUS};
use crate::worker::errors::WorkerError;
use crate::worker::models::{WorkerClient, WorkerSession};

/// Verify the worker's grace period and the baseline compile before planning, cloning, applying run settings or executing.
pub async fn start_worker(
    client: &WorkerClient,
    baseline: &SnapshotInput,
) -> Result<WorkerSession, WorkerError> {
    let grace = match control_grace() {
        Ok(grace) => grace,
        Err(error) => {
            refuse(client, &error, b"worker-control-grace-refused").await;
            return Err(error);
        }
    };
    let expected = match client.execution().await {
        Err(WorkerError::UnreadableExecution(detail)) => {
            let error = WorkerError::NewerServer {
                version: baseline.sqb_version.clone(),
                detail,
            };
            refuse(client, &error, b"worker-unreadable-request").await;
            return Err(error);
        }
        expected => expected?,
    };
    if let Err(error) = verify_execution(baseline, &expected) {
        let error = WorkerError::Verification(error);
        refuse(client, &error, b"worker-verification-failed").await;
        return Err(error);
    }
    if client.heartbeat().await?.cancel_requested {
        return Err(WorkerError::Cancelled);
    }
    let event_id = Uuid::new_v5(&expected.claim.claim_id, b"worker-started");
    let session = start_session(client.clone(), (expected, grace)).await?;
    client.report(event_id, RunChange::Started).await?;
    Ok(session)
}

/// Fail the run with why the worker can't run it, such as a request it can't read or a project that differs from the pinned snapshot, retrying a busy store or a lost response with the same event; the supervisor's own exit reason only applies if this report doesn't land, or if a cancel was requested, which it records as cancelled. A server from before reason codes refuses the code, so the report goes again without it.
async fn refuse(client: &WorkerClient, error: &WorkerError, tag: &[u8]) {
    if client
        .heartbeat()
        .await
        .is_ok_and(|heartbeat| heartbeat.cancel_requested)
    {
        return;
    }
    let event_id = Uuid::new_v5(&client.claim_id, tag);
    let (reason, reason_code) = match error {
        WorkerError::Verification(ControlError::Invalid(detail)) => (
            format!(
                "Couldn't run: the worker's project differs from the snapshot this run pinned ({detail}); nothing ran"
            ),
            RunReasonCode::RunRefused,
        ),
        error => (error.to_string(), RunReasonCode::WorkerStartFailed),
    };
    let finished = |reason_code: Option<RunReasonCode>| RunChange::Finished {
        outcome: RunOutcome::Failed,
        reason: reason.clone(),
        reason_code,
        exit_code: None,
    };
    let mut change = finished(Some(reason_code));
    let mut attempt: usize = 1;
    loop {
        match client.report(event_id, change.clone()).await {
            Err(WorkerError::OlderServer(_))
                if matches!(
                    change,
                    RunChange::Finished {
                        reason_code: Some(_),
                        ..
                    }
                ) =>
            {
                change = finished(None);
                continue;
            }
            Err(WorkerError::Transport(_)) if attempt < REFUSAL_ATTEMPTS => {}
            Err(WorkerError::Rejected(status))
                if attempt < REFUSAL_ATTEMPTS && status.as_u16() == STORE_BUSY_STATUS => {}
            _ => return,
        }
        attempt += 1;
        tokio::time::sleep(REFUSAL_RETRY_DELAY).await;
    }
}
