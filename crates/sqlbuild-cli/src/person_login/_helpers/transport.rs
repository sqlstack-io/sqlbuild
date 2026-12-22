//! HTTPS identity is verified; redirects cannot forward person credentials to another origin.

use dagnet_api::api::models::ApiErrorBody;
use dagnet_api::api::models::MutationResponse;
use dagnet_commands::person_login::main::rejection::rejection;
use dagnet_commands::person_login::main::target_path::target_path;
use dagnet_server::platform::models::PersonWorkRequest;

use dagnet_server::scheduler::models::SensorEventChoice;
use sqlbuild_orchestration::runs::models::PastRunsRead;
use sqlbuild_orchestration::sensors::models::SensorTrialEvents;
use sqlbuild_orchestration::snapshots::models::NodeSql;
use uuid::Uuid;

use crate::person_login::models::{Bootstrap, LocationTarget};
use dagnet_commands::person_login::main::authorized::authorized;
use dagnet_commands::person_login::models::{PersonClient, PersonCredential};

pub(crate) async fn node_sql(
    client: &PersonClient,
    credential: &PersonCredential,
    (location, target, node): (Uuid, &str, &str),
) -> Result<Option<NodeSql>, std::io::Error> {
    let path = target_path(client, (location, target), &["nodes", node, "sql"])?;
    send_json(
        authorized(client, reqwest::Method::GET, &path, credential)?,
        (
            "read published SQL from",
            "SQL inspection",
            "an invalid SQL inspection result",
        ),
    )
    .await
}

/// Whether the server queued the request; `false` means this request ID was already queued.
pub(crate) async fn warehouse_sync(
    client: &PersonClient,
    credential: &PersonCredential,
    (location, target): (Uuid, &str),
    reason: &str,
) -> Result<bool, std::io::Error> {
    let path = target_path(client, (location, target), &["warehouse-syncs"])?;
    let request = PersonWorkRequest {
        request_id: Uuid::now_v7(),
        reason: reason.into(),
    };
    send_json::<MutationResponse>(
        authorized(client, reqwest::Method::POST, &path, credential)?.json(&request),
        (
            "request a warehouse sync from",
            "Warehouse sync request",
            "an invalid warehouse sync response",
        ),
    )
    .await
    .map(|response| response.applied)
}

/// The published sensor and the events `choice` picks; a refusal carries the server's reason.
pub(crate) async fn sensor_events(
    client: &PersonClient,
    credential: &PersonCredential,
    (location, target, name): (Uuid, &str, &str),
    choice: &SensorEventChoice,
) -> Result<SensorTrialEvents, std::io::Error> {
    let path = target_path(client, (location, target), &["sensors", name, "events"])?;
    let response = authorized(client, reqwest::Method::GET, &path, credential)?
        .query(&choice.query())
        .send()
        .await
        .map_err(|_| std::io::Error::other("could not read sensor events from the server"))?;
    if response.status() == reqwest::StatusCode::CONFLICT {
        let body: ApiErrorBody = response
            .json()
            .await
            .map_err(|_| std::io::Error::other("server returned an invalid error response"))?;
        return Err(std::io::Error::other(body.error));
    }
    if !response.status().is_success() {
        return Err(rejection(
            crate::person_login::constants::LOGIN_HOST.program,
            response,
            "Reading sensor events",
        )
        .await);
    }
    response
        .json()
        .await
        .map_err(|_| std::io::Error::other("server returned invalid sensor events"))
}

/// The location targets the signed-in person can view.
pub(crate) async fn location_targets(
    client: &PersonClient,
    credential: &PersonCredential,
) -> Result<Vec<LocationTarget>, std::io::Error> {
    send_json::<Bootstrap>(
        authorized(
            client,
            reqwest::Method::GET,
            "/api/control/bootstrap",
            credential,
        )?,
        (
            "read locations from",
            "Location lookup",
            "an invalid location list",
        ),
    )
    .await
    .map(|bootstrap| bootstrap.access.locations)
}

/// Each failure names the action, e.g. "could not read published SQL from the server".
async fn send_json<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
    (unreachable, action, result): (&str, &str, &str),
) -> Result<T, std::io::Error> {
    let response = request
        .send()
        .await
        .map_err(|_| std::io::Error::other(format!("could not {unreachable} the server")))?;
    if !response.status().is_success() {
        return Err(rejection(
            crate::person_login::constants::LOGIN_HOST.program,
            response,
            action,
        )
        .await);
    }
    response
        .json()
        .await
        .map_err(|_| std::io::Error::other(format!("server returned {result}")))
}

/// What each run `ids` names selected, didn't finish and skipped in the location and target, or why one can't be read.
pub(crate) async fn past_runs(
    client: &PersonClient,
    credential: &PersonCredential,
    (location, target): (Uuid, &str),
    ids: &[String],
) -> Result<PastRunsRead, std::io::Error> {
    let path = target_path(client, (location, target), &["selection", "runs"])?;
    send_json(
        authorized(client, reqwest::Method::GET, &path, credential)?
            .query(&[("ids", ids.join(","))]),
        (
            "read past runs from",
            "Reading past runs",
            "invalid past runs",
        ),
    )
    .await
}
