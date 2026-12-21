//! A served location, a server with chosen anonymous republish settings, and the calls a script or browser makes to it without credentials.

use std::collections::BTreeMap;

use reqwest::header;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::main::openapi_document::openapi_document;
use crate::api::models::ServerFacts;
use crate::api::tests::helpers::check_in;
use crate::authorization::tests::location_helpers::create_location;
use crate::runs::tests::helpers::snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_api::tls::main::client_builder::client_builder;
use dagnet_server::api::models::AnonymousRepublish;
use dagnet_server::api::models::{ApiAuthentication, HumanLogin};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// A password-login server whose anonymous republish is `settings`.
pub(crate) fn facts(settings: AnonymousRepublish) -> (ApiAuthentication, ServerFacts) {
    (
        ApiAuthentication {
            login: HumanLogin::Password("https://control.example.com".into()),
            ..ApiAuthentication::default()
        },
        ServerFacts {
            anonymous_republish: settings,
            ..ServerFacts::default()
        },
    )
}

/// A location with a published, checking-in development target.
pub(crate) async fn served_location(store: &ControlStore) -> Uuid {
    migrate_store(store).await.expect("migrate");
    let location = create_location(store, "orders", "test-owner")
        .await
        .expect("location");
    publish_snapshot(store, &snapshot(location))
        .await
        .expect("publish");
    check_in(store, location, "development").await;
    location
}

/// Republish work queued for `target` of `location`.
pub(crate) async fn queued_republishes(
    store: &ControlStore,
    (location, target): (Uuid, &str),
) -> i64 {
    let transaction = begin(store, TransactionMode::Read).await.expect("begin");
    let (transaction, rows) = query(
        transaction,
        "SELECT COUNT(*) AS queued FROM sqb_location_work WHERE location_id=$1 AND target=$2",
        vec![Parameter::Id(location), Parameter::Text(target.to_owned())],
    )
    .await
    .expect("count");
    commit(transaction).await.expect("commit");
    rows[0]["queued"].as_i64().expect("count")
}

/// `request` as a browser or script sends it to the server's address, with `extra` headers; an `extra` `host` or `origin` replaces the server's own, and an empty one drops it.
fn addressed(request: reqwest::RequestBuilder, extra: &[(&str, &str)]) -> reqwest::RequestBuilder {
    let replaced = |name: &str| {
        extra
            .iter()
            .any(|(other, _)| other.eq_ignore_ascii_case(name))
    };
    [
        ("host", "control.example.com"),
        ("origin", "https://control.example.com"),
    ]
    .iter()
    .filter(|(name, _)| !replaced(name))
    .chain(extra)
    .filter(|(_, value)| !value.is_empty())
    .fold(request, |request, (name, value)| {
        request.header(*name, *value)
    })
}

/// The statuses of a republish request, its status read and the discovered sets read, each with `extra` headers, who the request was recorded as, and whether the republish answer may be stored.
pub(crate) async fn republish_calls(
    url: &str,
    location: Uuid,
    extra: &[(&str, &str)],
) -> (u16, u16, u16, Option<String>, Option<String>) {
    let client = client_builder().build().expect("HTTP client");
    let base = format!("{url}/api/control/locations/{location}/targets/development");
    let request_id = Uuid::now_v7();
    let requested = addressed(client.post(format!("{base}/republish")), extra)
        .json(&json!({"request_id": request_id, "reason": "fulfilment 0.58.0 deployed"}))
        .send()
        .await
        .expect("republish");
    let requested_status = requested.status().as_u16();
    let caching = requested
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body: Value = requested.json().await.unwrap_or(Value::Null);
    let status = addressed(client.get(format!("{base}/republish/{request_id}")), extra)
        .send()
        .await
        .expect("status");
    let discovered = addressed(client.get(format!("{base}/discovered")), extra)
        .send()
        .await
        .expect("discovered");
    (
        requested_status,
        status.status().as_u16(),
        discovered.status().as_u16(),
        body["requested_by"].as_str().map(str::to_owned),
        caching,
    )
}

/// `path` with `{location_id}` as `location`, `{target}` as `development` and every other parameter as a fresh ID.
fn filled(path: &str, location: Uuid) -> String {
    let named = path
        .replace("{location_id}", &location.to_string())
        .replace("{target}", "development");
    let mut pieces = named.split('{');
    let head: String = pieces.next().unwrap_or_default().to_owned();
    pieces.fold(head, |filled, piece| {
        let rest = piece.split_once('}').map_or(piece, |(_, rest)| rest);
        format!("{filled}{}{rest}", Uuid::now_v7())
    })
}

/// Every route the API documents, by method and path, with the status it answers a request carrying no credentials.
pub(crate) async fn anonymous_statuses(
    url: &str,
    location: Uuid,
) -> BTreeMap<(String, String), u16> {
    let client = client_builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .expect("HTTP client");
    let mut statuses = BTreeMap::new();
    for (path, item) in openapi_document().paths.paths {
        let operations = [
            ("GET", item.get.is_some()),
            ("POST", item.post.is_some()),
            ("PUT", item.put.is_some()),
            ("DELETE", item.delete.is_some()),
            ("PATCH", item.patch.is_some()),
        ];
        for (method, _) in operations.into_iter().filter(|(_, documented)| *documented) {
            let request = client.request(
                method.parse().expect("method"),
                format!("{url}{}", filled(&path, location)),
            );
            let status = addressed(request, &[])
                .json(&json!({}))
                .send()
                .await
                .map_or(0, |response| response.status().as_u16());
            statuses.insert((method.to_owned(), path.clone()), status);
        }
    }
    statuses
}
