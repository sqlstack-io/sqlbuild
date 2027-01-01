//! Bind the shared scheduler to project jobs and sensor evaluation.
use crate::runs::models::RunRequest;
use crate::scheduler::_helpers::unreadable_trigger::{skip_failed_sensor, skip_unreadable_trigger};
use crate::scheduler::models::ProjectScheduler;
use crate::sensors::models::SensorDefinition;
use crate::sensors::models::{RunScope, ScopedRequest};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::models::RunOrigin;
use dagnet_server::scheduler::types::PublishedSchedule;
use dagnet_server::sensors::main::begin_sensor_evaluation::begin_sensor_evaluation;
use dagnet_server::sensors::main::complete_sensor::complete_sensor;
use dagnet_store::store::models::ControlTransaction;

use dagnet_server::scheduler::types::SchedulerHost;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ChangeKey, ControlStore};

use uuid::Uuid;
impl SchedulerHost for ProjectScheduler {
    const MONITOR_BATCH_SIZE: usize = dagnet_server::runs::constants::MONITOR_BATCH_SIZE;
    fn log(line: &str) {
        crate::health::main::log_server_line::log_server_line(line);
    }
    fn trigger_change(id: Uuid) -> ChangeKey {
        dagnet_server::changes::models::Change::Trigger(id).into()
    }
    async fn monitor(store: &ControlStore, lease: &SchedulerLease) -> Result<usize, ControlError> {
        dagnet_server::runs::main::execution::monitor_runs::monitor_runs::<
            crate::runs::models::SqlRunHost,
        >(store, lease)
        .await
    }
    async fn skip(
        store: &ControlStore,
        lease: &SchedulerLease,
        id: Uuid,
        error: Option<&ControlError>,
    ) -> Result<(), ControlError> {
        match error {
            Some(error) => skip_failed_sensor(store, lease, id, error).await,
            None => skip_unreadable_trigger(store, lease, id).await,
        }
    }
    type Definition = dagnet_server::declarations::models::TriggerDefinition;
    type Job = crate::declarations::types::JobDefinition;
    type Kind = dagnet_server::runs::models::RunKind;
    type Inputs = crate::runs::models::FrozenJobInputs;
    fn decode(
        row: dagnet_store::store::types::Row,
    ) -> Result<PublishedSchedule<Self>, ControlError> {
        crate::snapshots::main::reads::decode_published_row::decode_published_row(row)
    }
    fn schedule(trigger: &PublishedSchedule<Self>) -> &dagnet_control::scheduler::models::Schedule {
        &trigger.definition_json.schedule
    }
    fn queues(trigger: &PublishedSchedule<Self>) -> bool {
        trigger.job_json.overlap.is_queue()
    }
    fn covers(request: &serde_json::Value) -> bool {
        ScopedRequest::scope_of(request).is_ok_and(|scope| scope != RunScope::Filtered)
    }
    async fn freeze(
        transaction: ControlTransaction,
        trigger: &PublishedSchedule<Self>,
    ) -> Result<(ControlTransaction, Self::Inputs), ControlError> {
        crate::runs::main::requests::frozen_job_inputs::frozen_job_inputs(
            transaction,
            trigger.snapshot_id,
            (trigger.run_kind, &trigger.job_json),
        )
        .await
    }
    async fn queue(
        transaction: ControlTransaction,
        (trigger, inputs): (&PublishedSchedule<Self>, &Self::Inputs),
        (run_id, tick_id): (Uuid, Uuid),
    ) -> Result<ControlTransaction, ControlError> {
        let request = RunRequest {
            run_id,
            location_id: trigger.location_id,
            target: trigger.target.clone(),
            snapshot_id: trigger.snapshot_id,
            image_id: trigger.image_id.clone(),
            kind: trigger.run_kind,
            command: inputs.command,
            origin: RunOrigin::Schedule,
            job_key: Some(trigger.job_key.clone()),
            parent_run_id: None,
            root_run_id: run_id,
            trigger_id: Some(trigger.trigger_id),
            tick_id: Some(tick_id),
            rerun_of_run_id: None,
            requested_by: "system:scheduler".into(),
            priority: 0,
            selection: trigger.job_json.selection.clone(),
            write_set: inputs.write_set.clone(),
            settings: inputs.settings.clone(),
            window: None,
            job_concurrency_limits: trigger.job_json.job_concurrency_limits.clone(),
            narrowing: None,
            jobs: Default::default(),
            job_settings: Default::default(),
            retry: None,
            member_attempt: None,
            chain_run_id: None,
            stale_reads: Vec::new(),
            adhoc_group: None,
            member_audits: Default::default(),
            load: false,
            inherited_window: false,
            named_sinks: Default::default(),
        };
        crate::runs::main::requests::queue_run::queue_run(transaction, &request).await
    }
    async fn sensor(
        store: &ControlStore,
        lease: &SchedulerLease,
        (trigger_id, origin): (Uuid, Option<&str>),
    ) -> Result<Option<usize>, ControlError> {
        let Some(request) =
            begin_sensor_evaluation::<SensorDefinition>(store, lease, (trigger_id, origin)).await?
        else {
            return Ok(None);
        };
        complete_sensor(store, lease, &request).await?;
        Ok(Some(0))
    }
}
