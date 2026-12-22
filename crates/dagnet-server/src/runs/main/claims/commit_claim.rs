use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::LeaseStep;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// Invalidate stale member pages and fence the writer before exposing the claim.
pub async fn commit_claim(
    mut transaction: ControlTransaction,
    lease: &SchedulerLease,
    run_id: Uuid,
    refrozen: bool,
) -> Result<(), ControlError> {
    if refrozen {
        (transaction, _) = query(
            transaction,
            "UPDATE {prefix}runs SET node_set_storage_id=last_event_storage_id WHERE run_id=$1",
            vec![Parameter::Id(run_id)],
        )
        .await?;
    }
    let (transaction, _) = query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "claiming the next run",
                run_id: None,
            },
        )
        .await?,
    )
    .await?;
    Ok(())
}
