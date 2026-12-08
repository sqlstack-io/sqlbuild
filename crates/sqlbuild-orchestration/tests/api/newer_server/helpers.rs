//! A newer or older server in front of the real API: a newer one adds a field to a worker's execution, an older one refuses report fields it predates, and both pass the rest of a worker's requests through.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::Method;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{MethodRouter, any, get};
use futures_util::future::OptionFuture;
use serde_json::Value;

use crate::api::tests::test_types::{NewerEdit, NewerServer as Newer, TestApi};
use crate::store::errors::ControlError;
use crate::tls::main::client_builder::client_builder;

/// Serve a newer server over `real` that makes `edit` to a worker's execution.
pub(crate) async fn newer_server(real: &str, edit: NewerEdit) -> TestApi {
    serve_over(real, edit, any(passthrough)).await
}

/// Serve a server over `real` that predates node warnings and reason codes: its execution says nothing of them, and it refuses a report that carries either as unprocessable, as its strict reader did.
pub(crate) async fn older_server(real: &str) -> TestApi {
    serve_over(real, None, any(older_passthrough)).await
}

async fn serve_over(real: &str, edit: NewerEdit, passthrough: MethodRouter<Newer>) -> TestApi {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("newer server socket");
    let url = format!(
        "http://{}",
        listener.local_addr().expect("newer server address")
    );
    let application = Router::new()
        .route("/api/runs/{run_id}/execution", get(execution))
        .route("/api/runs/{run_id}/{endpoint}", passthrough)
        .with_state(Newer {
            real: real.trim_end_matches('/').to_owned(),
            edit,
        });
    let (shutdown, signal) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        axum::serve(listener, application)
            .with_graceful_shutdown(async {
                let _ = signal.await;
            })
            .await
            .map_err(ControlError::from)
    });
    TestApi {
        url,
        shutdown,
        task,
    }
}

/// The real execution, with the newer server's edit made.
async fn execution(
    State(newer): State<Newer>,
    Path(run_id): Path<String>,
    headers: HeaderMap,
) -> axum::Json<Value> {
    let mut body: Value = forward(
        &newer,
        reqwest::Method::GET,
        (&run_id, "execution"),
        (headers, Bytes::new()),
    )
    .await
    .1
    .json()
    .await
    .expect("execution JSON");
    let replaced: Option<Value> = newer.edit.and_then(|(path, value)| {
        let (field, parents) = path.split_last()?;
        let parent: String = parents.iter().map(|part| format!("/{part}")).collect();
        body.pointer_mut(&parent)?.as_object_mut()?.insert(
            (*field).to_owned(),
            serde_json::from_str(value).expect("the edit's JSON"),
        )
    });
    drop(replaced);
    axum::Json(body)
}

/// Any other run request, such as an event or a heartbeat, passed to the real API unchanged.
async fn passthrough(
    State(newer): State<Newer>,
    Path((run_id, endpoint)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Bytes) {
    let method = reqwest::Method::from_bytes(method.as_str().as_bytes()).expect("method");
    let (status, response) = forward(&newer, method, (&run_id, &endpoint), (headers, body)).await;
    (status, response.bytes().await.expect("real API response"))
}

/// A report naming warnings or a reason code refused as unprocessable, as an older server's strict reader did; any other request passed through.
async fn older_passthrough(
    state: State<Newer>,
    path: Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Bytes) {
    let names = |field: &[u8]| body.windows(field.len()).any(|part| part == field);
    let newer_field = names(b"\"warnings\"") || names(b"\"reason_code\"");
    let forwarded = (!newer_field).then(|| passthrough(state, path, method, headers, body));
    OptionFuture::from(forwarded)
        .await
        .unwrap_or((StatusCode::UNPROCESSABLE_ENTITY, Bytes::new()))
}

/// Send the worker's request to the real API with its credential and content type.
async fn forward(
    newer: &Newer,
    method: reqwest::Method,
    (run_id, endpoint): (&str, &str),
    (mut headers, body): (HeaderMap, Bytes),
) -> (StatusCode, reqwest::Response) {
    headers.remove(axum::http::header::HOST);
    headers.remove(axum::http::header::CONTENT_LENGTH);
    let request = client_builder()
        .build()
        .expect("HTTP client")
        .request(
            method,
            format!("{}/api/runs/{run_id}/{endpoint}", newer.real),
        )
        .headers(headers)
        .body(body);
    let response: reqwest::Response = request.send().await.expect("real API");
    (
        StatusCode::from_u16(response.status().as_u16()).expect("status"),
        response,
    )
}

/// The reason a worker of release `version` gives for a request with a part it can't read.
pub(crate) fn refusal(version: &str, unreadable: &str) -> String {
    format!(
        "this worker runs SQLBuild {version} and can't read a run request from a newer server ({unreadable}); upgrade the location"
    )
}
