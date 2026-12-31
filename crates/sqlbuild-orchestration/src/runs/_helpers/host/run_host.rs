//! SQLBuild as the run core's host: where its runs' facts, definitions, permissions and requests come from.

use crate::authorization::models::Action;
use crate::runs::models::RunChange;
use crate::runs::models::RunChangeRequest;
use crate::runs::models::RunClaim;
use crate::runs::models::RunCommand;
use crate::runs::models::RunNodeRecord;
use crate::runs::models::RunNodesRecord;
use crate::runs::models::RunRecord;
use crate::runs::models::RunRequest;
use crate::runs::models::SqlRunHost;
use dagnet_server::groups::models::VersionPolicy;
use dagnet_server::runs::models::RunOrigin;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunRetry;
use dagnet_server::runs::types::RunPermission;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use uuid::Uuid;

impl dagnet_server::runs::types::RunHost for SqlRunHost {
    type Request = RunRequest;
    type Change = RunChange;
    type ChangeRequest = RunChangeRequest;
    type Claim = RunClaim;
    const UNREADABLE_SNAPSHOT: &'static str = crate::snapshots::constants::UNREADABLE_SNAPSHOT;
    const RUN_RECORD_UNREADABLE: &'static str = crate::snapshots::constants::RUN_RECORD_UNREADABLE;

    async fn release_mismatch(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Option<String>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let Some(server) = crate::releases::main::release_version::release_version() else {
            return Ok((transaction, None));
        };
        let (transaction, rows) = dagnet_store::store::main::query::query(
            transaction,
            "SELECT sqb_version FROM {prefix}snapshots WHERE snapshot_id=$1",
            vec![dagnet_store::store::models::Parameter::Id(snapshot_id)],
        )
        .await?;
        let published_by: Option<&str> = rows
            .first()
            .and_then(|row| row.get("sqb_version"))
            .and_then(serde_json::Value::as_str);
        let reason = published_by
            .filter(|published_by| *published_by != server)
            .map(|published_by| {
                format!(
                    "this run's snapshot was published by SQLBuild {published_by} and the server runs SQLBuild {server}; publish it again from a location that runs SQLBuild {server}"
                )
            });
        Ok((transaction, reason))
    }
    type Record = RunRecord;
    /// The frozen request is read once, as `frozen_request`: it holds every selected node, so each copy costs as much as the rest of the row many times over.
    const RUN_FIELDS: &'static str = "s.sqb_version, r.ignored_audit_failures, r.authored_json AS command, r.request_json AS frozen_request";
    /// Checks are recorded apart from run nodes, so only models and other nodes are listed.
    const LISTED_NODE_KINDS: &'static str = "'node'";
    type RunNodes = RunNodesRecord;

    fn invocation_tables() -> Vec<&'static str> {
        sqlbuild_recall::schema::constants::INVOCATION_TABLES
            .iter()
            .map(|table| sqlbuild_recall::schema::main::table_spec::table_spec(*table).name)
            .collect()
    }

    async fn describe_records(
        transaction: dagnet_store::store::models::ControlTransaction,
        mut runs: Vec<RunRecord>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Vec<RunRecord>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let transaction =
            crate::runs::_helpers::groups::versions::version_policies(transaction, &mut runs)
                .await?;
        let transaction = crate::runs::_helpers::lifecycle::failure_causes::failure_causes(
            transaction,
            &mut runs,
        )
        .await?;
        Ok((transaction, runs))
    }

    fn describe_events(
        mut runs: Vec<RunRecord>,
        events: &[dagnet_server::runs::types::SchedulerEvent],
    ) -> Result<Vec<RunRecord>, dagnet_store::store::errors::ControlError> {
        crate::runs::_helpers::groups::versions::skipped_versions(&mut runs, events)?;
        Ok(runs)
    }

    type NodeRecord = RunNodeRecord;
    type Definitions = crate::declarations::models::Definitions;
    type Job = crate::declarations::types::JobDefinition;
    type FitCache = Option<crate::runs::models::Starter>;
    const VERSION_SKIPPED_EVENT: &'static str =
        sqlbuild_core::event_export::constants::VERSION_SKIPPED_EVENT_TYPE;
    const MEMBER_NEWER_VERSION_EVENT: &'static str =
        sqlbuild_core::event_export::constants::MEMBER_NEWER_VERSION_EVENT_TYPE;

    async fn refit_member(
        transaction: dagnet_store::store::models::ControlTransaction,
        runs: (&RunRequest, &RunRequest),
        version: (&dagnet_store::store::types::Row, &mut Self::FitCache),
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            dagnet_server::runs::models::VersionFit<RunRequest>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::groups::versions::version_fit(transaction, runs, version).await
    }

    async fn version_policy(
        transaction: dagnet_store::store::models::ControlTransaction,
        group: &RunRequest,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Option<VersionPolicy>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::groups::versions::group_policy(transaction, group).await
    }

    async fn node_inputs(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
        selection: &BTreeSet<String>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            BTreeSet<String>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, nodes) =
            crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes(
                transaction,
                snapshot_id,
                selection,
            )
            .await?;
        let inputs: BTreeSet<String> = nodes
            .values()
            .filter_map(|node| node.definition.get("deps"))
            .filter_map(serde_json::Value::as_array)
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect();
        Ok((transaction, inputs))
    }

    fn version_skipped(
        request: &RunRequest,
        (job_group_run_id, started_generation): (Uuid, i64),
        skip: &dagnet_server::runs::models::SkippedVersion,
    ) -> (&'static str, serde_json::Value) {
        let platform = crate::platform::types::PlatformEvent::VersionSkipped {
            location_id: request.location_id,
            target: request.target.clone(),
            job_group_run_id,
            run_id: request.run_id,
            job_key: request.job_key.clone().unwrap_or_default(),
            skipped_generation: skip.generation,
            started_generation,
            reason_code: skip.reason_code.clone(),
            message: skip.message.clone(),
        };
        (
            platform.event_type(),
            serde_json::json!({"platform": platform}),
        )
    }

    fn launch_failed(
        request: &RunChangeRequest,
        claim_id: Uuid,
        code: &str,
    ) -> (&'static str, serde_json::Value) {
        let platform = crate::platform::types::PlatformEvent::LaunchFailed {
            run_id: request.run_id,
            claim_id,
            code: code.to_owned(),
        };
        (
            platform.event_type(),
            serde_json::json!({"platform": platform}),
        )
    }

    fn run_failed<'a>(
        transaction: dagnet_store::store::models::ControlTransaction,
        ended: (&'a RunChangeRequest, RunOutcome),
        origin: Option<&'a str>,
    ) -> dagnet_server::runs::types::HookFuture<'a, dagnet_store::store::models::ControlTransaction>
    {
        Box::pin(
            crate::runs::_helpers::lifecycle::run_failure::publish_run_failure(
                transaction,
                ended,
                origin,
            ),
        )
    }

    async fn authorize_run(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        (request, action): (&RunRequest, dagnet_server::runs::models::RunAction),
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            dagnet_auth::credentials::models::AuditContext,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::permissions::authorize_execution(
            transaction,
            credentials,
            (request, Action::for_run(action)),
        )
        .await
    }

    async fn authorize_runs(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        (requests, action): (&[RunRequest], dagnet_server::runs::models::RunAction),
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::permissions::authorize_executions(
            transaction,
            credentials,
            (requests, Action::for_run(action)),
        )
        .await
    }

    async fn authorize_action(
        transaction: dagnet_store::store::models::ControlTransaction,
        credentials: (&dagnet_auth::credentials::models::AuditContext, Uuid),
        action: dagnet_server::runs::models::RunAction,
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, _) =
            dagnet_auth::access::main::decisions::authorize_person::authorize_person(
                transaction,
                credentials,
                &crate::authorization::types::PermissionScope::action(
                    Action::for_run(action),
                    None,
                ),
                dagnet_server::api::models::DefaultRole::None,
            )
            .await?;
        Ok(transaction)
    }

    fn next_attempt(
        latest: &RunRequest,
        (run_id, attempt): (Uuid, u8),
        (selection, write_set): dagnet_server::runs::types::NodeScope,
        requested_by: Option<&str>,
    ) -> RunRequest {
        RunRequest {
            run_id,
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(latest.run_id),
            chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
            requested_by: requested_by.map_or_else(|| latest.requested_by.clone(), str::to_owned),
            selection,
            write_set,
            retry: None,
            member_attempt: Some(attempt),
            ..latest.clone()
        }
    }

    async fn failure_policy(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
        job_key: &str,
        groups: bool,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            dagnet_server::runs::types::FailurePolicy,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, mut frozen) =
            crate::declarations::main::definitions::frozen_definitions::frozen_definitions(
                transaction,
                [snapshot_id],
            )
            .await?;
        let policy = frozen
            .take(snapshot_id)
            .map(|definitions| job_policy(&definitions, job_key, groups));
        Ok((transaction, policy))
    }

    async fn rerun_scope(
        transaction: dagnet_store::store::models::ControlTransaction,
        source: &RunRequest,
        nodes: &BTreeSet<String>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            (BTreeSet<String>, BTreeSet<String>),
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::rerun::rerun_scope(transaction, source, nodes).await
    }

    async fn frozen_rerun(
        transaction: dagnet_store::store::models::ControlTransaction,
        context: &dagnet_auth::credentials::models::AuditContext,
        rerun: &dagnet_server::runs::models::RerunRequest,
    ) -> Result<
        (dagnet_store::store::models::ControlTransaction, RunRequest),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, (_, request)) = crate::runs::_helpers::requests::rerun::frozen_rerun(
            transaction,
            (context, None),
            rerun,
        )
        .await?;
        Ok((transaction, request))
    }

    async fn frozen_retry(
        transaction: dagnet_store::store::models::ControlTransaction,
        ids: (Uuid, Uuid),
        retry: (&BTreeSet<String>, String),
    ) -> Result<
        (dagnet_store::store::models::ControlTransaction, RunRequest),
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::_helpers::requests::rerun::frozen_retry(transaction, ids, retry).await
    }

    async fn queue_run(
        transaction: dagnet_store::store::models::ControlTransaction,
        request: &RunRequest,
    ) -> Result<
        dagnet_store::store::models::ControlTransaction,
        dagnet_store::store::errors::ControlError,
    > {
        crate::runs::main::requests::queue_run::queue_run(transaction, request).await
    }

    async fn retry_reads(
        store: &dagnet_store::store::models::ControlStore,
        source: &RunRequest,
        failed: &str,
    ) -> Result<(BTreeSet<String>, BTreeSet<String>), dagnet_store::store::errors::ControlError>
    {
        crate::runs::_helpers::lifecycle::retry_reads::retry_reads(store, source, failed).await
    }

    /// The attempted assets whose own retry policy replaced their jobs' `[retry]`, as their snapshot published them.
    async fn self_retried_nodes(
        store: &dagnet_store::store::models::ControlStore,
        source: &RunRequest,
        attempted: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, dagnet_store::store::errors::ControlError> {
        let snapshot = crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes(
            store,
            source.snapshot_id,
        )
        .await?;
        Ok(attempted
            .iter()
            .filter(|key| {
                snapshot.get(key.as_str()).is_some_and(|node| {
                    node.definition
                        .get(crate::snapshots::constants::OWN_RETRY_FIELD)
                        == Some(&serde_json::Value::Bool(true))
                })
            })
            .cloned()
            .collect())
    }

    async fn blocked_nodes(
        store: &dagnet_store::store::models::ControlStore,
        snapshot_id: Uuid,
        nodes: (&BTreeSet<String>, &BTreeSet<String>),
    ) -> Result<BTreeSet<String>, dagnet_store::store::errors::ControlError> {
        let snapshot =
            crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes(store, snapshot_id)
                .await?;
        Ok(crate::runs::_helpers::requests::past_runs::blocked_nodes(
            &snapshot, None, nodes,
        ))
    }

    fn widen_retry(
        mut queued: RunRequest,
        source: &RunRequest,
        (built, writes): (&BTreeSet<String>, BTreeSet<String>),
    ) -> RunRequest {
        queued.selection.extend(built.iter().cloned());
        queued.write_set.extend(writes);
        queued.jobs.clone_from(&source.jobs);
        crate::runs::_helpers::lifecycle::pinned_jobs::narrow_pinned_jobs(&mut queued);
        queued
    }

    fn narrow_retry(
        mut retry: RunRequest,
        (selection, write_set): (BTreeSet<String>, BTreeSet<String>),
    ) -> RunRequest {
        retry.selection = selection;
        retry.write_set = write_set;
        crate::runs::_helpers::lifecycle::pinned_jobs::narrow_pinned_jobs(&mut retry);
        retry
    }

    fn member_retry(
        source: &RunRequest,
        (retry_id, attempt): (Uuid, u8),
        (selection, write_set): (BTreeSet<String>, BTreeSet<String>),
        retry: RunRetry,
    ) -> RunRequest {
        RunRequest {
            run_id: retry_id,
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(source.run_id),
            chain_run_id: Some(source.chain_run_id.unwrap_or(source.run_id)),
            requested_by: dagnet_server::runs::constants::RETRY_ACTOR.into(),
            selection,
            write_set,
            retry: Some(retry),
            member_attempt: Some(attempt),
            stale_reads: Vec::new(),
            adhoc_group: None,
            ..source.clone()
        }
    }

    async fn decode_definitions(
        snapshot_id: Uuid,
        rows: Vec<dagnet_store::store::types::Row>,
    ) -> Result<Self::Definitions, dagnet_store::store::errors::ControlError> {
        let documents = tokio::task::spawn_blocking(move || {
            dagnet_server::snapshots::main::read_bodies::read_bodies(rows, "kind")
        })
        .await??;
        crate::declarations::models::Definitions::frozen(snapshot_id, &documents)
    }

    fn log(line: &str) {
        crate::health::main::log_server_line::log_server_line(line);
    }

    const DEFINITION_DOCUMENTS: &'static [&'static str] =
        &crate::declarations::constants::DEFINITION_DOCUMENTS;

    fn group_declaration<'a>(
        request: &'a RunRequest,
        definitions: &'a Self::Definitions,
    ) -> Option<&'a crate::declarations::types::JobGroupDefinition> {
        request.group_declaration(definitions)
    }

    async fn definitions(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_id: Uuid,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Self::Definitions,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, mut frozen) =
            crate::declarations::main::definitions::frozen_definitions::frozen_definitions(
                transaction,
                [snapshot_id],
            )
            .await?;
        Ok((transaction, frozen.take(snapshot_id)?))
    }

    fn planned_nodes(request: &RunRequest) -> dagnet_server::runs::models::PlannedNodes {
        use dagnet_server::runs::models::PlannedNodes;
        match request.command {
            RunCommand::Clone => PlannedNodes::Narrowed,
            RunCommand::Janitor => PlannedNodes::Replaced,
            _ => PlannedNodes::Fixed,
        }
    }

    const CHECK_KEY_PREFIX: &'static str = crate::runs::constants::AUDIT_KEY_PREFIX;

    fn rewrites_own_history(request: &RunRequest) -> bool {
        crate::runs::_helpers::requests::permissions::rewrites_history(
            request,
            std::slice::from_ref(request),
        )
    }

    async fn node_materializations(
        mut transaction: dagnet_store::store::models::ControlTransaction,
        listed: &BTreeMap<Uuid, BTreeSet<String>>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            BTreeMap<Uuid, BTreeMap<String, String>>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
        use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
        let mut materializations: BTreeMap<Uuid, BTreeMap<String, String>> = BTreeMap::new();
        for (snapshot_id, nodes) in listed {
            let decoded = match decoded_snapshot_nodes(*snapshot_id) {
                Some(shared) => shared,
                None => {
                    let read;
                    (transaction, read) =
                        read_snapshot_nodes(transaction, *snapshot_id, nodes).await?;
                    std::sync::Arc::new(read)
                }
            };
            let found = materializations.entry(*snapshot_id).or_default();
            for node in nodes {
                if let Some(materialization) = decoded
                    .get(node)
                    .and_then(|definition| definition.definition.get("materialization"))
                    .and_then(serde_json::Value::as_str)
                {
                    found.insert(node.clone(), materialization.to_owned());
                }
            }
        }
        Ok((transaction, materializations))
    }

    async fn database_files(
        transaction: dagnet_store::store::models::ControlTransaction,
        snapshot_ids: &BTreeSet<Uuid>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            BTreeMap<Uuid, String>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files(
            transaction,
            snapshot_ids,
        )
        .await
    }

    async fn append_event(
        transaction: dagnet_store::store::models::ControlTransaction,
        event: dagnet_server::events::models::ControlEvent<'_>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            dagnet_server::runs::models::AppendedEvent,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, outcome) =
            crate::store_recall::main::append_control_event::append_control_event(
                transaction,
                event,
            )
            .await?;
        Ok((transaction, outcome.into()))
    }

    async fn append_events<'a>(
        transaction: dagnet_store::store::models::ControlTransaction,
        invocation: (
            &'a str,
            Vec<dagnet_server::events::models::ControlEvent<'a>>,
        ),
    ) -> Result<
        (dagnet_store::store::models::ControlTransaction, Vec<i64>),
        dagnet_store::store::errors::ControlError,
    > {
        crate::store_recall::main::append_control_events::append_control_events(
            transaction,
            invocation,
        )
        .await
    }

    async fn append_events_of_runs(
        transaction: dagnet_store::store::models::ControlTransaction,
        events: Vec<dagnet_server::events::models::ControlEvent<'_>>,
    ) -> Result<
        (
            dagnet_store::store::models::ControlTransaction,
            Vec<dagnet_server::runs::models::AppendedEvent>,
        ),
        dagnet_store::store::errors::ControlError,
    > {
        let (transaction, outcomes) =
            crate::store_recall::main::append_control_events_of_runs::append_control_events_of_runs(
                transaction,
                events,
            )
            .await?;
        Ok((transaction, outcomes.into_iter().map(Into::into).collect()))
    }
}

impl From<crate::store_recall::models::RecallAppendOutcome>
    for dagnet_server::runs::models::AppendedEvent
{
    fn from(outcome: crate::store_recall::models::RecallAppendOutcome) -> Self {
        Self {
            inserted: outcome.inserted,
            storage_id: outcome.storage_id,
            conflicting: outcome.conflict.is_some(),
        }
    }
}

/// The failure policy job `job_key` declares in `definitions`, or with `groups` the job a group of that name runs.
fn job_policy(
    definitions: &crate::declarations::models::Definitions,
    job_key: &str,
    groups: bool,
) -> Option<dagnet_server::declarations::models::OnFailure> {
    if let Some(job) = definitions.jobs.get(job_key) {
        return job.on_failure;
    }
    if !groups {
        return None;
    }
    definitions.groups.get(job_key)?.job.on_failure
}

impl RunPermission for Action {
    const RERUN: Self = Self::RunRerun;
    const CANCEL: Self = Self::RunCancel;
}
