//! Terminal facts exercise claim release through the public run lifecycle.

use crate::runs::models::SqlRunHost;
use crate::runs::models::{RunChange, RunChangeRequest, RunClaim};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

pub(crate) async fn finish(store: &ControlStore, lease: &SchedulerLease, claim: &RunClaim) {
    let request = RunChangeRequest {
        event_id: Uuid::new_v5(&claim.claim_id, b"test-finished"),
        run_id: claim.request.run_id,
        claim_id: Some(claim.claim_id),
        change: RunChange::Finished {
            outcome: RunOutcome::Failed,
            reason: "synthetic worker exit".into(),
            reason_code: Some(RunReasonCode::RunProcessLost),
            exit_code: Some(1),
            help: None,
        },
    };
    let uncoded = RunChangeRequest {
        event_id: Uuid::new_v5(&claim.claim_id, b"test-finished-uncoded"),
        change: RunChange::Finished {
            outcome: RunOutcome::Failed,
            reason: "synthetic worker exit".into(),
            reason_code: None,
            exit_code: Some(1),
            help: None,
        },
        ..request.clone()
    };
    assert!(
        matches!(
            change_run::<SqlRunHost>(store, RunAuthority::Scheduler(lease), &uncoded).await,
            Err(ControlError::Invalid(message)) if message == "the server ends a run failed only with a reason code"
        ),
        "the scheduler never fails a run without saying why"
    );
    assert!(
        change_run::<SqlRunHost>(store, RunAuthority::Scheduler(lease), &request)
            .await
            .expect("terminate claimed work")
    );
    assert!(
        !change_run::<SqlRunHost>(store, RunAuthority::Scheduler(lease), &request)
            .await
            .expect("retry terminal fact")
    );
}
