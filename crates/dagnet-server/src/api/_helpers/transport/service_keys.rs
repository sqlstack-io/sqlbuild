//! A service account's key authenticates person routes from any peer, whatever the sign-in mode.
use crate::api::_helpers::transport::presented_key::presented_key;

use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::api::main::{
    transport::_context_of::context_of, transport::_deny::deny,
    transport::_private_cache_control::private_cache_control,
};
use crate::api::models::{DefaultRole, KeyRefusals};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::constants::KEY_REFUSAL_INTERVAL_SECONDS;
use dagnet_auth::credentials::main::service_keys::authenticate_service_key::authenticate_service_key;
use dagnet_auth::credentials::main::service_keys::record_refused_key::record_refused_key;
use dagnet_auth::credentials::main::service_keys::record_service_key_use::record_service_key_use;
use dagnet_auth::credentials::models::{AuthenticatedPerson, ServiceKeyCheck, ServiceKeyIdentity};
use dagnet_store::store::models::ControlStore;

/// Forget refusals beyond this many keys; at worst a refusal is audited again sooner.
const REFUSALS_KEPT: usize = 10_000;

pub(crate) async fn optional(
    State((state, prefix)): State<((ControlStore, KeyRefusals), &'static str)>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    match presented_key(request.headers(), prefix).map(str::to_owned) {
        Some(key) => keyed_request(&state, (request, next), &key).await,
        None => Ok(next.run(request).await),
    }
}

pub(crate) async fn required(
    State((state, prefix)): State<((ControlStore, KeyRefusals), &'static str)>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let mut response = match presented_key(request.headers(), prefix).map(str::to_owned) {
        Some(key) => keyed_request(&state, (request, next), &key).await?,
        None => deny(&context_of(&request))?,
    };
    private_cache_control(&mut response);
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

/// Runs the request as the key's service account, without the default role; a known key refused is audited.
async fn keyed_request(
    (store, refusals): &(ControlStore, KeyRefusals),
    (mut request, next): (Request, Next),
    key: &str,
) -> Result<Response, ApiError> {
    let mut context = context_of(&request);
    let now = Utc::now();
    match authenticate_service_key(store, key, now).await? {
        ServiceKeyCheck::Accepted(identity) => {
            context.actor = format!("principal:{}", identity.principal_id);
            context.granting_role = "service-key".into();
            let extensions = request.extensions_mut();
            extensions.insert(context);
            extensions.insert(AuthenticatedPerson(identity.principal_id, None));
            crate::health::main::note_request::note_request(|timings| {
                *timings
                    .person_id
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some(identity.principal_id);
            });
            extensions.insert(DefaultRole::None);
            extensions.insert(identity);
            let response = next.run(request).await;
            note_use(store, (identity, response.status()), now).await;
            Ok(response)
        }
        ServiceKeyCheck::Refused {
            principal_id,
            key_id,
            reason,
        } => {
            if refusal_due(refusals, key_id) {
                record_refused_key(store, &context, (principal_id, key_id, reason)).await?;
            }
            deny(&context)
        }
        ServiceKeyCheck::Unknown => deny(&context),
    }
}

/// Moves the key's last use for a request that wasn't refused; a failed write never fails the call it describes.
async fn note_use(
    store: &ControlStore,
    (identity, status): (ServiceKeyIdentity, StatusCode),
    now: DateTime<Utc>,
) {
    if !matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
        drop(record_service_key_use(store, identity, now).await);
    }
}

/// Whether `key_id`'s refusal is audited now: at most once an interval, so a retrying script can't flood the log.
fn refusal_due(refusals: &KeyRefusals, key_id: Uuid) -> bool {
    let Ok(mut seen) = refusals.0.lock() else {
        return true;
    };
    let now = Instant::now();
    let interval = Duration::from_secs(KEY_REFUSAL_INTERVAL_SECONDS);
    if seen
        .get(&key_id)
        .is_some_and(|last| now.duration_since(*last) < interval)
    {
        return false;
    }
    if seen.len() >= REFUSALS_KEPT {
        seen.clear();
    }
    seen.insert(key_id, now);
    true
}
