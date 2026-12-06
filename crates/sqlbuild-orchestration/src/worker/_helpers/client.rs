//! A worker's authenticated HTTP requests carry only its own run and claim.

use reqwest::header::HeaderValue;
use sqlbuild_recall::records::models::OutputChunk;
use uuid::Uuid;

use crate::api::errors::ClientError;
use crate::api::main::client_response::client_response;
use crate::api::main::client_response_headers::client_response_headers;
use crate::api::models::{ApiErrorBody, MutationResponse};
use crate::runs::constants::{ACCEPTS_HEADER, NODE_WARNINGS_CAPABILITY};
use crate::runs::models::HeartbeatResponse;
use crate::runs::models::{
    OutputPublication, RunChange, RunChangeBatchReceipt, RunChangeRequest, RunExecution,
};
use crate::worker::constants::MAX_REFUSAL_REASON_CHARS;
use crate::worker::errors::WorkerError;
use crate::worker::models::WorkerClient;

/// Decode a run execution, refusing one with any part this release can't read: a field it would drop at any depth, or a field or variant it can't decode.
pub(crate) fn read_execution(body: serde_json::Value) -> Result<RunExecution, WorkerError> {
    let mut ignored: Option<String> = None;
    let mut note = |path: serde_ignored::Path<'_>| {
        ignored.get_or_insert_with(|| path.to_string());
    };
    let decoded = serde_path_to_error::deserialize::<_, RunExecution>(
        serde_ignored::Deserializer::new(body, &mut note),
    );
    match (decoded, ignored) {
        (Err(error), _) => Err(WorkerError::UnreadableExecution(unreadable_part(
            &error.path().to_string(),
            &error.inner().to_string(),
        ))),
        (Ok(_), Some(field)) => Err(WorkerError::UnreadableExecution(format!(
            "unknown field `{field}`"
        ))),
        (Ok(execution), None) => Ok(execution),
    }
}

/// Serde's message without the list of what it expected, then where in the execution it failed, such as ``unknown variant `x` in `claim.request.command` ``.
fn unreadable_part(path: &str, message: &str) -> String {
    let head: &str = message.split(", expected").next().unwrap_or(message);
    match path {
        "" | "." => head.to_owned(),
        path => format!("{head} in `{path}`"),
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
            Self {
                connection: self.connection.independent()?,
                ..self.clone()
            }
        };
        Ok(std::thread::Builder::new()
            .name(name.into())
            .spawn(move || send(&independent, &runtime))?)
    }

    /// Fetch the launcher's immutable request, not the location's latest deployment; a field this release can't read refuses it rather than run part of what was asked. What the server takes beyond the first report contract comes in a header, which older workers ignore.
    pub async fn execution(&self) -> Result<RunExecution, WorkerError> {
        let (headers, body): (_, serde_json::Value) = client_response_headers(
            self.connection
                .client
                .get(format!("{}execution", self.run_url)),
        )
        .await?;
        let mut execution: RunExecution = read_execution(body)?;
        execution.accepts_node_warnings = headers
            .get_all(ACCEPTS_HEADER)
            .iter()
            .any(lists_node_warnings);
        if execution.claim.request.run_id != self.run_id
            || execution.claim.claim_id != self.claim_id
        {
            return Err(WorkerError::Configuration(
                "execution response does not match the worker's run and claim",
            ));
        }
        Ok(execution)
    }

    /// Call with the same event ID and payload when retrying an uncertain response.
    pub async fn report(&self, event_id: Uuid, change: RunChange) -> Result<bool, WorkerError> {
        let request = RunChangeRequest {
            event_id,
            run_id: self.run_id,
            claim_id: Some(self.claim_id),
            change,
        };
        let result: MutationResponse = client_response(
            self.connection
                .client
                .post(format!("{}events", self.run_url))
                .json(&request),
        )
        .await
        .map_err(|error| match error {
            ClientError::Rejected(reqwest::StatusCode::UNPROCESSABLE_ENTITY) => {
                WorkerError::OlderServer
            }
            other => other.into(),
        })?;
        Ok(result.applied)
    }

    /// Send queued changes in order; a retried batch keeps its event IDs, so each change is stored once. A batch the server refuses as invalid or conflicting fails with the reason it gives.
    pub(crate) async fn report_batch(
        &self,
        changes: &[RunChangeRequest],
    ) -> Result<RunChangeBatchReceipt, ClientError> {
        let response = self
            .connection
            .client
            .post(format!("{}events/batches", self.run_url))
            .json(&serde_json::json!({ "changes": changes }))
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response.json().await.map_err(reqwest::Error::without_url)?);
        }
        if !matches!(
            status,
            reqwest::StatusCode::BAD_REQUEST | reqwest::StatusCode::CONFLICT
        ) {
            return Err(ClientError::Rejected(status));
        }
        match response.json::<ApiErrorBody>().await {
            Ok(body) => Err(ClientError::Refused {
                status,
                reason: body.error.chars().take(MAX_REFUSAL_REASON_CHARS).collect(),
            }),
            Err(_) => Err(ClientError::Rejected(status)),
        }
    }

    /// Retry the same chunks after an uncertain response; differing retries never overwrite bytes.
    pub async fn publish_output(
        &self,
        chunks: &[OutputChunk],
    ) -> Result<OutputPublication, WorkerError> {
        Ok(client_response(
            self.connection
                .client
                .post(format!("{}output", self.run_url))
                .json(chunks),
        )
        .await?)
    }

    /// Send one batch of run output; a retried batch is stored once.
    pub async fn publish_output_batch(
        &self,
        batch: &crate::run_output::models::OutputBatch,
    ) -> Result<crate::run_output::models::OutputBatchReceipt, ClientError> {
        client_response(
            self.connection
                .client
                .post(format!("{}output/batches", self.run_url))
                .json(batch),
        )
        .await
    }

    /// Run independently from warehouse execution; cancellation is a cooperative request.
    pub async fn heartbeat(&self) -> Result<HeartbeatResponse, WorkerError> {
        Ok(client_response(
            self.connection
                .client
                .post(format!("{}heartbeat", self.run_url)),
        )
        .await?)
    }
}

/// Whether one `x-sqlbuild-accepts` header line lists node warnings among its comma-separated capabilities.
fn lists_node_warnings(value: &HeaderValue) -> bool {
    value
        .as_bytes()
        .split(|byte| *byte == b',')
        .any(|capability| capability.trim_ascii() == NODE_WARNINGS_CAPABILITY.as_bytes())
}
