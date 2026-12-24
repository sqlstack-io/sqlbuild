//! What SQLBuild projects show of their published jobs, triggers and snapshots.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_control::scheduler::models::Schedule;
use dagnet_server::declarations::models::PublishedDeclarations;
use dagnet_server::declarations::types::{PublishedGroups, PublishedReadHost};
use dagnet_server::scheduler::models::SensorEventChoice;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::Value;
use uuid::Uuid;

use crate::declarations::_helpers::documents::decode_declarations;
use crate::declarations::_helpers::job_detail::{cursor_type, shown_settings};
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::declarations::models::{JobWork, ShownVariable, TriggerDeclaration};
use crate::declarations::types::JobDefinition;
use crate::runs::main::listings::reads_variable_values::reads_variable_values;
use crate::runs::main::listings::shown_variables::shown_variables;
use crate::runs::models::{RunWork, SqlRunHost};
use crate::sensors::_helpers::events::trial::sensor_events;
use crate::sensors::models::{SensorDefinition, SensorTrialEvents};
use crate::snapshots::constants::DECLARATIONS_DOCUMENT;
use crate::snapshots::main::reads::newest_connections::newest_connections;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::models::ConnectionDetails;

impl PublishedReadHost for SqlRunHost {
    type Trigger = TriggerDeclaration;
    fn schedule(trigger: &TriggerDeclaration) -> Result<Option<Schedule>, ControlError> {
        Ok(match trigger {
            TriggerDeclaration::Schedule(definition) => Some(definition.schedule.clone()),
            TriggerDeclaration::Sensor(_) => None,
        })
    }
    type Sensor = SensorDefinition;
    /// A sensor's source, a job's variable values and its declaration can hold warehouse SQL, so they need view.sql on every current node.
    async fn may_read_sources(
        transaction: ControlTransaction,
        principal_id: Uuid,
        target: (Uuid, &str, BTreeSet<String>),
    ) -> Result<(ControlTransaction, bool), ControlError> {
        reads_variable_values(transaction, principal_id, target).await
    }
    async fn declarations(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<(ControlTransaction, PublishedDeclarations), ControlError> {
        let (transaction, documents) =
            read_snapshot_documents(transaction, snapshot_id, Some(&[DECLARATIONS_DOCUMENT]))
                .await?;
        Ok((transaction, decode_declarations(&documents)?))
    }
    type Work = JobWork;
    type ShownWork = RunWork;
    fn shown_work(work: &JobWork) -> RunWork {
        work.run_work()
    }
    /// The settings a run executes with, `vars` shown as variables; a `defer_*` value that is not a target name is withheld.
    type Variables = Vec<ShownVariable>;
    fn shown_settings(
        job: &JobDefinition,
        values: bool,
    ) -> (BTreeMap<String, Value>, Vec<ShownVariable>) {
        let (settings, variables) = shown_variables(job.work.run_settings(&job.settings), values);
        (shown_settings(&settings), variables)
    }
    async fn groups(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<(ControlTransaction, PublishedGroups<JobWork>), ControlError> {
        let (transaction, mut frozen) = frozen_definitions(transaction, [snapshot_id]).await?;
        Ok((transaction, frozen.take(snapshot_id)?.groups))
    }
    async fn cursor_type(
        transaction: ControlTransaction,
        snapshot_id: Uuid,
        selection: &BTreeSet<String>,
    ) -> Result<(ControlTransaction, Option<String>), ControlError> {
        let (transaction, nodes) = read_snapshot_nodes(transaction, snapshot_id, selection).await?;
        Ok((transaction, cursor_type(&nodes)))
    }
    type Trial = SensorTrialEvents;
    async fn sensor_trial(
        transaction: ControlTransaction,
        scope: (Uuid, &str),
        sensor: (&str, &SensorEventChoice),
        origin: Option<&str>,
    ) -> Result<(ControlTransaction, Result<SensorTrialEvents, String>), ControlError> {
        sensor_events(transaction, (scope, sensor), origin).await
    }
    /// Each publication's non-secret connection settings, with the warehouse each of its jobs builds on.
    type Connection = ConnectionDetails;
    async fn connections(
        transaction: ControlTransaction,
        scope: Vec<Parameter>,
    ) -> Result<(ControlTransaction, BTreeMap<Uuid, ConnectionDetails>), ControlError> {
        newest_connections(transaction, scope).await
    }
}
