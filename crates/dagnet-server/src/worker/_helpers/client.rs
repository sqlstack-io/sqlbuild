use crate::worker::models::WorkerConnection;
use crate::worker::types::Execution;
use dagnet_api::api::errors::ClientError;
use dagnet_api::api::main::client_refusal::client_refusal;
use dagnet_api::api::main::client_response::client_response;
use uuid::Uuid;
/// Decode a run execution, refusing one with any part this release can't read: a field it would drop at any depth, or a field or variant it can't decode.
fn read_execution<T: Execution>(body: serde_json::Value) -> Result<T, String> {
    let mut ignored: Option<String> = None;
    let mut note = |path: serde_ignored::Path<'_>| {
        ignored.get_or_insert_with(|| path.to_string());
    };
    let decoded =
        serde_path_to_error::deserialize::<_, T>(serde_ignored::Deserializer::new(body, &mut note));
    match (decoded, ignored) {
        (Err(error), _) => Err(unreadable_part(
            &error.path().to_string(),
            &error.inner().to_string(),
        )),
        (Ok(_), Some(field)) => Err(format!("unknown field `{field}`")),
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

impl WorkerConnection {
    pub fn identity(&self) -> (Uuid, Uuid) {
        (self.run_id, self.claim_id)
    }
    pub fn independent(&self) -> Result<Self, ClientError> {
        Ok(Self {
            connection: self.connection.independent()?,
            ..self.clone()
        })
    }
    async fn post<T: serde::Serialize + ?Sized, R: serde::de::DeserializeOwned>(
        &self,
        endpoint: &str,
        body: &T,
    ) -> Result<R, ClientError> {
        client_response(
            self.connection
                .client
                .post(format!("{}{endpoint}", self.run_url))
                .json(body),
        )
        .await
    }

    pub async fn recall<T: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        batch: &T,
    ) -> Result<R, ClientError> {
        self.post("recall", batch).await
    }
    /// Fetch the launcher's immutable request, not the location's latest deployment; a field this release can't read refuses it rather than run part of what was asked.
    pub async fn execution<T: Execution, E: From<ClientError>>(
        &self,
        unreadable: impl FnOnce(String) -> E,
    ) -> Result<T, E> {
        let body: serde_json::Value = client_response(
            self.connection
                .client
                .get(format!("{}execution", self.run_url)),
        )
        .await?;
        let execution: T = read_execution(body).map_err(unreadable)?;
        if execution.identity() != self.identity() {
            return Err(ClientError::Configuration(
                "execution response does not match the worker's run and claim",
            )
            .into());
        }
        Ok(execution)
    }

    pub async fn report<T: serde::Serialize>(&self, request: &T) -> Result<bool, ClientError> {
        let response: dagnet_api::api::models::MutationResponse =
            self.post("events", request).await?;
        Ok(response.applied)
    }
    /// Send queued changes in order; a retried batch keeps its event IDs, so each change is stored once. A batch the server refuses as invalid or conflicting fails with the reason it gives.
    pub async fn report_batch<T: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        changes: &[T],
    ) -> Result<R, ClientError> {
        let response = self
            .connection
            .client
            .post(format!("{}events/batches", self.run_url))
            .json(&serde_json::json!({ "changes": changes }))
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        if response.status().is_success() {
            return Ok(response.json().await.map_err(reqwest::Error::without_url)?);
        }
        Err(client_refusal(response).await)
    }

    /// Retry the same chunks after an uncertain response; differing retries never overwrite bytes.
    pub async fn publish_output<T: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        chunks: &[T],
    ) -> Result<R, ClientError> {
        self.post("output", chunks).await
    }

    /// Send one batch of run output; a retried batch is stored once.
    pub async fn publish_output_batch(
        &self,
        batch: &crate::run_output::models::OutputBatch,
    ) -> Result<crate::run_output::models::OutputBatchReceipt, ClientError> {
        self.post("output/batches", batch).await
    }

    /// Run independently from warehouse execution; cancellation is a cooperative request.
    pub async fn heartbeat<T: serde::de::DeserializeOwned>(&self) -> Result<T, ClientError> {
        client_response(
            self.connection
                .client
                .post(format!("{}heartbeat", self.run_url)),
        )
        .await
    }
}

impl WorkerConnection {
    /// Run `send` on a new thread named `name` with its own runtime and HTTP connection, so what it sends never queues behind the build's requests.
    pub fn sender_thread<E: From<ClientError> + From<std::io::Error>>(
        &self,
        name: &str,
        send: impl FnOnce(Self, &tokio::runtime::Runtime) + Send + 'static,
    ) -> Result<std::thread::JoinHandle<()>, E> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let independent = {
            let _entered = runtime.enter();
            self.independent()?
        };
        Ok(std::thread::Builder::new()
            .name(name.into())
            .spawn(move || send(independent, &runtime))?)
    }
}
