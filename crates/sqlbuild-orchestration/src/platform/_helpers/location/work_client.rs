//! The authenticated client verifies every leased request's location, target and instance.

use uuid::Uuid;

use crate::api::models::ChangeNotice;
use crate::node_states::models::ChangedBuildReport;
use crate::platform::constants::{PREVIEW_COPY_TIMEOUT, WORK_WAKE_STREAM, WORK_WAKE_TOPICS};
use crate::platform::models::{
    LocationHealthObservation, LocationHealthReport, LocationWorkClaim, LocationWorkClient,
    LocationWorkPoll, LocationWorkProgress, LocationWorkResult,
};
use crate::run_output::models::{
    RecallDeliveryCursor, RecallDeliveryInvocation, RecallDeliveryPage,
};
use crate::warehouse_metadata::models::{
    MetadataBatch, PreviewCopy, PreviewCopyRead, StatisticsDueRead, StatisticsRead,
    WarehouseRecordHashRead, WarehouseRecordHashes, WarehouseRecordRemoval, WarehouseScanTokenRead,
    WarehouseScanTokenSave, WarehouseScanTokens, WarehouseSyncDue, WarehouseSyncDueRead,
    WarehouseSyncResponse, WarehouseWatermarkRead,
};
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::client_refusal::client_refusal;
use dagnet_api::api::main::client_response::client_response;
use dagnet_api::api::models::MutationResponse;

impl LocationWorkClient {
    /// Follows `target`'s change feed, calling `wake` each time the server says work was queued for this location or the feed may have missed it, until the feed ends or reaches its time limit. A change notice it cannot read wakes it too, since it may have been about work; keepalives never do.
    pub async fn follow_work_wakes(
        &self,
        target: &str,
        wake: impl Fn(),
    ) -> Result<(), ClientError> {
        let endpoint = self.connection.endpoint(&[
            "api",
            "locations",
            &self.location_id.to_string(),
            "targets",
            target,
            "changes",
        ])?;
        let mut response = self
            .connection
            .client
            .get(endpoint)
            .timeout(WORK_WAKE_STREAM)
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        if !response.status().is_success() {
            return Err(client_refusal(response).await);
        }
        let mut feed: FeedRead = Default::default();
        loop {
            let chunk = match response.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => return Ok(()),
                Err(error) if error.is_timeout() => return Ok(()),
                Err(error) => return Err(error.without_url().into()),
            };
            feed.0.extend_from_slice(&chunk);
            let (read, woken) = work_woken(feed);
            feed = read;
            if woken {
                wake();
            }
        }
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
    ) -> Result<Vec<LocationHealthObservation>, ClientError> {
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

    /// The worker invocations of the target's runs that ended at or after `since`, oldest run first.
    pub async fn recall_deliveries(
        &self,
        target: &str,
        since: chrono::DateTime<chrono::Utc>,
    ) -> Result<Vec<RecallDeliveryInvocation>, ClientError> {
        let mut endpoint = self.target_endpoint(target, &["recall-deliveries"])?;
        endpoint.query_pairs_mut().append_pair(
            "since",
            &since.to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
        );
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
        self.mutate(&format!("{request_id}/progress"), progress)
            .await
    }

    /// Retain the same request, claim and result when retrying an uncertain acknowledgement.
    pub async fn complete(
        &self,
        request_id: Uuid,
        result: &LocationWorkResult,
    ) -> Result<bool, ClientError> {
        self.mutate(&request_id.to_string(), result).await
    }

    /// Post `body` to `path` under the work endpoint; whether the server applied it.
    async fn mutate(&self, path: &str, body: &impl serde::Serialize) -> Result<bool, ClientError> {
        let response: MutationResponse = client_response(
            self.connection
                .client
                .post(format!("{}{path}", self.work_url))
                .json(body),
        )
        .await?;
        Ok(response.applied)
    }
}

/// A change feed's unread bytes, and the event and data of the frame under way.
pub(crate) type FeedRead = (Vec<u8>, Vec<u8>, Vec<u8>);

/// Reads each whole line of a change feed's unread bytes into the frame under way (its event and data), giving back what is left of all three and whether a frame it finished should wake the location: a change notice naming work queued for it or a feed that may have missed some, or a change notice it cannot read.
pub(crate) fn work_woken((mut pending, mut event, mut data): FeedRead) -> (FeedRead, bool) {
    let mut woken = false;
    while let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
        let line: Vec<u8> = pending.drain(..=end).collect();
        let line: &[u8] = line.trim_ascii_end();
        if let Some(field) = line.strip_prefix(b"event:") {
            event = field.trim_ascii().to_vec();
        } else if let Some(field) = line.strip_prefix(b"data:") {
            data.extend_from_slice(field);
        } else if line.is_empty() {
            woken |= event == b"changed"
                && match serde_json::from_slice::<ChangeNotice>(&data) {
                    Ok(notice) => WORK_WAKE_TOPICS.contains(&notice.topic.as_str()),
                    Err(_) => true,
                };
            event.clear();
            data.clear();
        }
    }
    ((pending, event, data), woken)
}
