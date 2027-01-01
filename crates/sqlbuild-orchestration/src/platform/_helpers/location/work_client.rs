//! The authenticated client verifies every leased request's location, target and instance.

use uuid::Uuid;

use crate::node_states::models::ChangedBuildReport;
use crate::platform::constants::PREVIEW_COPY_TIMEOUT;
use crate::platform::models::{
    LocationHealthReport, LocationWorkClaim, LocationWorkClient, LocationWorkResult,
};
use crate::run_output::models::{RecallDeliveryCursor, RecallDeliveryPage};
use crate::warehouse_metadata::models::{
    CompatibilityViews, CompatibilityViewsRead, MetadataBatch, PreviewCopy, PreviewCopyRead,
    StatisticsDueRead, StatisticsRead, WarehouseRecordHashRead, WarehouseRecordHashes,
    WarehouseRecordRemoval, WarehouseScanTokenRead, WarehouseScanTokenSave, WarehouseScanTokens,
    WarehouseSyncDue, WarehouseSyncDueRead, WarehouseSyncResponse, WarehouseWatermarkRead,
};
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::client_response::client_response;
use dagnet_api::api::models::MutationResponse;
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_server::platform::models::LocationWorkProgress;
use dagnet_server::runs::models::{RecallDeliveryRunCursor, RecallDeliveryRunsPage};

impl LocationWorkClient {
    async fn checkout_read<T: serde::de::DeserializeOwned>(
        &self,
        target: &str,
        key: &str,
    ) -> Result<T, ClientError> {
        let endpoint = self.connection.endpoint(&[
            "api",
            "v1",
            "locations",
            &self.location_id.to_string(),
            "targets",
            target,
            "snapshots",
            key,
        ])?;
        client_response(self.connection.client.get(endpoint)).await
    }

    pub async fn uploads(&self, target: &str) -> Result<bool, ClientError> {
        self.checkout_read(target, "uploads").await
    }

    pub async fn pending_checkout(
        &self,
        target: &str,
    ) -> Result<Option<crate::platform::models::Checkout>, ClientError> {
        self.checkout_read(target, "pending").await
    }

    pub async fn active_checkout(
        &self,
        target: &str,
    ) -> Result<
        Option<(
            dagnet_server::platform::models::SnapshotRecord,
            Option<dagnet_store::snapshots::models::Source>,
            Vec<crate::warehouse_metadata::models::WarehouseStateLocation>,
        )>,
        ClientError,
    > {
        self.checkout_read(target, "active").await
    }

    pub async fn complete_checkout(
        &self,
        target: &str,
        id: Uuid,
        result: Result<&crate::snapshots::models::SnapshotInput, &str>,
    ) -> Result<(), ClientError> {
        let location = self.location_id.to_string();
        let id = id.to_string();
        let path = [
            "api",
            "v1",
            "locations",
            &location,
            "targets",
            target,
            "snapshots",
            "default",
            "requests",
            &id,
            match result {
                Ok(_) => "compiled",
                Err(_) => "error",
            },
        ];
        match result {
            Ok(input) => dagnet_server::platform::main::publication::send_snapshot::send_snapshot(
                &self.connection,
                &path,
                input,
            )
            .await
            .map(drop),
            Err(message) => {
                client_response(
                    self.connection
                        .client
                        .post(self.connection.endpoint(&path)?)
                        .json(message),
                )
                .await
            }
        }
    }

    pub async fn poll_calendar(
        &self,
        target: &str,
        session: Uuid,
    ) -> Result<Option<dagnet_server::calendars::models::CalendarRequest>, ClientError> {
        self.post_location(&["targets", target, "calendars", "poll"], &session)
            .await
    }

    pub async fn complete_calendar(
        &self,
        target: &str,
        reply: &dagnet_server::calendars::models::CalendarReply,
    ) -> Result<String, ClientError> {
        self.post_location(&["targets", target, "calendars", "complete"], reply)
            .await
    }

    /// Follows `target`'s change feed, calling `wake` each time the server says work was queued for this location or the feed may have missed it, until the feed ends or reaches its time limit. A change notice it cannot read wakes it too, since it may have been about work; keepalives never do.
    pub async fn follow_work_wakes(
        &self,
        target: &str,
        wake: impl Fn(),
    ) -> Result<(), ClientError> {
        dagnet_server::platform::main::work::follow_work_wakes::follow_work_wakes::<
            crate::node_states::models::NodeState,
        >(&self.connection, self.location_id, target, wake)
        .await
    }

    /// The mirrored history of the old-name views in one namespace, which its catalog page checks.
    pub async fn compatibility_views(
        &self,
        target: &str,
        request: &CompatibilityViewsRead,
    ) -> Result<CompatibilityViews, ClientError> {
        self.post_metadata((target, Some("compatibility-views")), request)
            .await
    }

    pub async fn statistics_due(
        &self,
        target: &str,
        request: &StatisticsDueRead,
    ) -> Result<StatisticsRead, ClientError> {
        self.post_metadata((target, Some("statistics-due")), request)
            .await
    }

    pub async fn report_health(&self, report: &LocationHealthReport) -> Result<bool, ClientError> {
        self.post_mutation(&["health"], report).await
    }

    /// The newest health observations of one target of this location, newest first.
    pub async fn recent_health(
        &self,
        target: &str,
    ) -> Result<
        Vec<dagnet_server::location_health::models::Observation<LocationHealthReport>>,
        ClientError,
    > {
        let mut endpoint = self.connection.endpoint(&[
            "api",
            "locations",
            &self.location_id.to_string(),
            "health",
        ])?;
        endpoint.query_pairs_mut().append_pair("target", target);
        client_response(self.connection.client.get(endpoint)).await
    }

    pub async fn metadata_watermark(
        &self,
        target: &str,
        request: &WarehouseWatermarkRead,
    ) -> Result<Option<chrono::DateTime<chrono::Utc>>, ClientError> {
        self.post_metadata((target, Some("watermark")), request)
            .await
    }

    /// One page of the record hashes the mirror of one state table holds, so a reconcile uploads only the rest.
    pub async fn record_hashes(
        &self,
        target: &str,
        request: &WarehouseRecordHashRead,
    ) -> Result<WarehouseRecordHashes, ClientError> {
        self.post_metadata((target, Some("record-hashes")), request)
            .await
    }

    /// After a complete read of a state table, remove the mirrored records it no longer holds.
    pub async fn remove_records(
        &self,
        target: &str,
        request: &WarehouseRecordRemoval,
    ) -> Result<WarehouseSyncResponse, ClientError> {
        self.post_metadata((target, Some("record-removal")), request)
            .await
    }

    /// The change tokens the target's state tables had after their last complete reads.
    pub async fn scan_tokens(
        &self,
        target: &str,
        request: &WarehouseScanTokenRead,
    ) -> Result<WarehouseScanTokens, ClientError> {
        self.post_metadata((target, Some("scan-tokens")), request)
            .await
    }

    /// Record or forget a state table's change token after a complete read.
    pub async fn save_scan_token(
        &self,
        target: &str,
        request: &WarehouseScanTokenSave,
    ) -> Result<WarehouseSyncResponse, ClientError> {
        self.post_metadata((target, Some("scan-token")), request)
            .await
    }

    pub async fn metadata_sync_due(
        &self,
        target: &str,
        request: &WarehouseSyncDueRead,
    ) -> Result<WarehouseSyncDue, ClientError> {
        self.post_metadata((target, Some("sync-due")), request)
            .await
    }

    /// The mirrored copy a plan preview plans from, so previewing never opens the warehouse.
    pub async fn preview_copy(
        &self,
        target: &str,
        request: &PreviewCopyRead,
    ) -> Result<PreviewCopy, ClientError> {
        let endpoint = self.target_endpoint(target, &["metadata", "preview-copy"])?;
        client_response(
            self.connection
                .client
                .post(endpoint)
                .json(request)
                .timeout(PREVIEW_COPY_TIMEOUT),
        )
        .await
    }

    /// Report what the default `sqb build --changed` runs, planned from the synced copy for `report.generation`.
    pub async fn report_changed_build(
        &self,
        target: &str,
        report: &ChangedBuildReport,
    ) -> Result<bool, ClientError> {
        self.post_mutation(&["targets", target, "changed-build"], report)
            .await
    }

    /// One page of the worker invocations and scheduler decisions of the target's runs that ended at or after `since`, after `after` when continuing.
    pub async fn recall_delivery_runs(
        &self,
        target: &str,
        since: chrono::DateTime<chrono::Utc>,
        after: Option<RecallDeliveryRunCursor>,
    ) -> Result<RecallDeliveryRunsPage, ClientError> {
        let mut endpoint = self.target_endpoint(target, &["recall-deliveries", "runs"])?;
        {
            let mut pairs = endpoint.query_pairs_mut();
            let time = |at: chrono::DateTime<chrono::Utc>| {
                at.to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
            };
            pairs.append_pair("since", &time(since));
            for (name, value) in [
                ("after_ended_at", after.map(|after| time(after.ended_at))),
                ("after_run_id", after.map(|after| after.run_id.to_string())),
                ("after_listed_at", after.map(|after| time(after.listed_at))),
            ] {
                if let Some(value) = value {
                    pairs.append_pair(name, &value);
                }
            }
        }
        client_response(self.connection.client.get(endpoint)).await
    }

    /// One page of an invocation's rows, from `after` when continuing; `None` once the server no longer holds it.
    pub async fn recall_delivery_page(
        &self,
        target: &str,
        (invocation_id, after): (&str, Option<RecallDeliveryCursor>),
    ) -> Result<Option<RecallDeliveryPage>, ClientError> {
        let mut endpoint = self.target_endpoint(target, &["recall-deliveries", "page"])?;
        {
            let mut pairs = endpoint.query_pairs_mut();
            pairs.append_pair("invocation", invocation_id);
            if let Some(after) = after {
                let table = serde_json::to_value(after.table)
                    .map_err(|_| ClientError::Configuration("unnamed Recall table"))?;
                pairs.append_pair("table", table.as_str().unwrap_or_default());
                pairs.append_pair("offset", &after.offset.to_string());
            }
        }
        match client_response(self.connection.client.get(endpoint)).await {
            Ok(page) => Ok(Some(page)),
            Err(ClientError::Rejected(reqwest::StatusCode::NOT_FOUND)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn target_endpoint(&self, target: &str, path: &[&str]) -> Result<reqwest::Url, ClientError> {
        let location_id = self.location_id.to_string();
        let mut segments = vec!["api", "locations", &location_id, "targets", target];
        segments.extend(path);
        self.connection.endpoint(&segments)
    }

    /// Metadata shares the location's scoped pool, not the scheduler's execution authority.
    pub async fn sync_metadata(
        &self,
        target: &str,
        batch: &MetadataBatch,
    ) -> Result<WarehouseSyncResponse, ClientError> {
        self.post_metadata((target, None), batch).await
    }

    /// Post `body` to this location's `path`; whether the server applied it.
    async fn post_mutation(
        &self,
        path: &[&str],
        body: &impl serde::Serialize,
    ) -> Result<bool, ClientError> {
        let response: MutationResponse = self.post_location(path, body).await?;
        Ok(response.applied)
    }

    async fn post_metadata<T: serde::de::DeserializeOwned>(
        &self,
        (target, read): (&str, Option<&str>),
        body: &impl serde::Serialize,
    ) -> Result<T, ClientError> {
        let mut path = vec!["targets", target, "metadata"];
        path.extend(read);
        self.post_location(&path, body).await
    }

    /// Post `body` to this location's `path` and decode the reply.
    async fn post_location<T: serde::de::DeserializeOwned>(
        &self,
        path: &[&str],
        body: &impl serde::Serialize,
    ) -> Result<T, ClientError> {
        let location_id = self.location_id.to_string();
        let mut segments = vec!["api", "locations", &location_id];
        segments.extend(path);
        let endpoint = self.connection.endpoint(&segments)?;
        client_response(self.connection.client.post(endpoint).json(body)).await
    }

    pub async fn poll(
        &self,
        poll: &LocationWorkPoll,
    ) -> Result<Option<LocationWorkClaim>, ClientError> {
        let claim: Option<LocationWorkClaim> = client_response(
            self.connection
                .client
                .post(format!("{}poll", self.work_url))
                .json(poll),
        )
        .await?;
        if claim.as_ref().is_some_and(|claim| {
            claim.request.location_id != self.location_id
                || claim.request.target != poll.target
                || claim.session_id != poll.session_id
        }) {
            return Err(ClientError::Configuration(
                "work response does not match this location, target and instance",
            ));
        }
        Ok(claim)
    }

    /// Report that the claim is still working on `request_id`; false once the work finished.
    pub async fn progress(
        &self,
        request_id: Uuid,
        progress: &LocationWorkProgress,
    ) -> Result<bool, ClientError> {
        dagnet_server::platform::main::work::post_work::post_work(
            &self.connection.client,
            &self.work_url,
            &format!("{request_id}/progress"),
            progress,
        )
        .await
    }

    /// Retain the same request, claim and result when retrying an uncertain acknowledgement.
    pub async fn complete(
        &self,
        request_id: Uuid,
        result: &LocationWorkResult,
    ) -> Result<bool, ClientError> {
        dagnet_server::platform::main::work::post_work::post_work(
            &self.connection.client,
            &self.work_url,
            &request_id.to_string(),
            result,
        )
        .await
    }
}
