//! A worker's authenticated HTTP requests carry only its own run and claim.

use sqlbuild_recall::records::models::OutputChunk;
use uuid::Uuid;

use crate::run_output::models::OutputPublication;
use crate::runs::models::{RunChange, RunChangeBatchReceipt, RunChangeRequest, RunExecution};
use crate::worker::errors::WorkerError;
use crate::worker::models::HeartbeatResponse;
use crate::worker::models::WorkerClient;
use dagnet_api::api::errors::ClientError;

impl dagnet_server::worker::types::Execution for RunExecution {
    fn identity(&self) -> (Uuid, Uuid) {
        (self.claim.request.run_id, self.claim.claim_id)
    }
}
impl WorkerClient {
    /// Run `send` on a new thread named `name` with its own runtime and HTTP connection, so what it sends never queues behind the build's requests.
    pub(crate) fn sender_thread(
        &self,
        name: &str,
        send: impl FnOnce(&Self, &tokio::runtime::Runtime) + Send + 'static,
    ) -> Result<std::thread::JoinHandle<()>, WorkerError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let independent = {
            let _entered = runtime.enter();
            Self(self.0.independent()?)
        };
        Ok(std::thread::Builder::new()
            .name(name.into())
            .spawn(move || send(&independent, &runtime))?)
    }

    pub async fn execution(&self) -> Result<RunExecution, WorkerError> {
        self.0.execution(WorkerError::UnreadableExecution).await
    }
    /// Call with the same event ID and payload when retrying an uncertain response.
    pub async fn report(&self, event_id: Uuid, change: RunChange) -> Result<bool, WorkerError> {
        let (run_id, claim_id) = self.0.identity();
        let request = RunChangeRequest {
            event_id,
            run_id,
            claim_id: Some(claim_id),
            change,
        };
        self.0.report(&request).await.map_err(|error| match error {
            ClientError::Rejected(reqwest::StatusCode::UNPROCESSABLE_ENTITY) => {
                WorkerError::OlderServer(None)
            }
            refused @ ClientError::Refused {
                status: reqwest::StatusCode::UNPROCESSABLE_ENTITY,
                ..
            } => WorkerError::OlderServer(Some(refused.to_string())),
            other => WorkerError::from(other),
        })
    }

    /// Send queued changes in order; a retried batch keeps its event IDs, so each change is stored once. A batch the server refuses as invalid or conflicting fails with the reason it gives.
    pub(crate) async fn report_batch(
        &self,
        changes: &[RunChangeRequest],
    ) -> Result<RunChangeBatchReceipt, ClientError> {
        self.0.report_batch(changes).await
    }
    /// Retry the same chunks after an uncertain response; differing retries never overwrite bytes.
    pub async fn publish_output(
        &self,
        chunks: &[OutputChunk],
    ) -> Result<OutputPublication, WorkerError> {
        Ok(self.0.publish_output(chunks).await?)
    }
    /// Send one batch of run output; a retried batch is stored once.
    pub async fn publish_output_batch(
        &self,
        batch: &dagnet_server::run_output::models::OutputBatch,
    ) -> Result<dagnet_server::run_output::models::OutputBatchReceipt, ClientError> {
        self.0.publish_output_batch(batch).await
    }
    pub async fn heartbeat(&self) -> Result<HeartbeatResponse, WorkerError> {
        Ok(self.0.heartbeat().await?)
    }
}
