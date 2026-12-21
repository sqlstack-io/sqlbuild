//! Job and trigger reads inside a caller's transaction, so authorization and results share one view.

use uuid::Uuid;

use crate::declarations::_helpers::job_detail::{
    Caps, DeclaredPools, ignores_audit_failures, pool_uses, run_concurrency,
};
use crate::declarations::models::{JobRecord, ProviderRecord, StoredJob, TriggerRecord};
use dagnet_control::scheduler::models::TickRecord;
use dagnet_server::declarations::models::PoolUse;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn triggers_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Vec<TriggerRecord>), ControlError> {
    query_records(transaction,
        "SELECT t.trigger_id, t.name, t.job_key, t.definition_json, s.status, s.last_tick_for, s.next_due_at \
         FROM sqb_triggers t JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         WHERE t.location_id=$1 AND t.target=$2 AND t.removed_in_snapshot_id IS NULL ORDER BY t.name",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())]).await
}

/// The target's current jobs and groups, each pool against this server's `caps`.
pub(crate) async fn jobs_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    caps: &Caps,
) -> Result<(ControlTransaction, Vec<JobRecord>), ControlError> {
    let (transaction, stored): (_, Vec<StoredJob>) = query_records(
        transaction,
        "SELECT job_key, kind, snapshot_id, definition_json FROM sqb_jobs \
         WHERE location_id=$1 AND target=$2 ORDER BY job_key",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())],
    )
    .await?;
    let declared: Vec<DeclaredPools<'_>> = stored
        .iter()
        .map(|job| (job.job_key.as_str(), &job.definition_json.pools))
        .collect();
    let pools: Vec<Vec<PoolUse>> = stored
        .iter()
        .map(|job| pool_uses((&job.job_key, &job.definition_json), &declared, caps))
        .collect();
    let jobs: Vec<JobRecord> = stored
        .into_iter()
        .zip(pools)
        .map(|(job, pools)| JobRecord {
            concurrency: run_concurrency(&job.definition_json),
            ignore_audit_failures: ignores_audit_failures(&job.definition_json),
            resolved_concurrency: job.definition_json.resolved_concurrency,
            job_key: job.job_key,
            kind: job.kind,
            description: job.definition_json.description,
            selection: job.definition_json.selection,
            pools,
            snapshot_id: job.snapshot_id,
            select: job.definition_json.select,
            declared_at: job.definition_json.declared_at,
            owner: job.definition_json.owner,
            overlap: job.definition_json.overlap,
            on_failure: job.definition_json.on_failure,
            work: job.definition_json.work.run_work(),
        })
        .collect();
    Ok((transaction, jobs))
}

/// The newest tick of every published trigger in the target, each found through the trigger-time index.
pub(crate) async fn latest_ticks_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Vec<TickRecord>), ControlError> {
    query_records(transaction,
        "SELECT k.tick_id, k.trigger_id, k.scheduled_for, k.evaluated_at, k.epoch, k.outcome, k.run_id, k.covered_by_run_id, k.active_run_id, \
         k.missed_count, k.first_missed_at, k.last_missed_at \
         FROM sqb_triggers t JOIN sqb_ticks k ON k.tick_id=(SELECT x.tick_id FROM sqb_ticks x WHERE x.trigger_id=t.trigger_id \
         ORDER BY x.scheduled_for DESC LIMIT 1) \
         WHERE t.location_id=$1 AND t.target=$2 AND t.removed_in_snapshot_id IS NULL",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())]).await
}

/// `provider` with the current jobs that select any of its nodes, and the nodes each selects.
pub(crate) fn with_provider_jobs(
    mut provider: ProviderRecord,
    jobs: &[JobRecord],
) -> ProviderRecord {
    provider.jobs.clear();
    provider.job_nodes.clear();
    for job in jobs {
        let selected: std::collections::BTreeSet<&String> = job.selection.iter().collect();
        let matched: Vec<String> = provider
            .nodes
            .iter()
            .filter(|key| selected.contains(key))
            .cloned()
            .collect();
        if !matched.is_empty() {
            provider.jobs.push(job.job_key.clone());
            provider.job_nodes.insert(job.job_key.clone(), matched);
        }
    }
    provider
}
