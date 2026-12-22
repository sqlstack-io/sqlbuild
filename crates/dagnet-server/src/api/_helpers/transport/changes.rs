//! Scoped invalidations, not a replayable event log or a second source of application data.

use crate::api::main::machine::_bearer::bearer;
use crate::api::main::machine::require_location::require_location;

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::Response;
use uuid::Uuid;

use crate::api::main::browser::_session_credentials::session_credentials;
use crate::api::models::ChangeFeed;
use crate::api::models::ChangeSubscriber;
use crate::api::models::DefaultRole;
use crate::api::types::ChangeWatch;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson, TokenIdentity};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/changes",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = ref("#/components/schemas/ChangeNotice"), content_type = "text/event-stream",
        description = "changed events: all, runs, run:<id>, ticks, snapshot:<location>, node_status:<target>, location_work (work was queued for this location), and a keepalive event every 15 s. Refetch REST on all/reconnect; no durable cursor. node_status carries version, previous_version and the changed states (empty when none changed), or full: refetch node states when full is set or previous_version is not the version held."),
        (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized")), security(("bearer" = [])))]
pub(crate) async fn subscribe<W: ChangeWatch>(
    (State(store), Extension(identity)): (State<ControlStore>, Extension<TokenIdentity>),
    (Extension(feed), Extension(cache)): (Extension<ChangeFeed<W::Topic>>, Extension<W::Cache>),
    Path((location_id, target)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    require_location(&identity, location_id)?;
    let subscriber = if identity.token_id.is_nil() {
        ChangeSubscriber::Development
    } else {
        ChangeSubscriber::Location(sensitive(bearer(&headers)?)?)
    };
    stream_changes::<W>((store, cache), feed, subscriber, (location_id, target)).await
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/changes",
    operation_id = "subscribeChanges",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = ref("#/components/schemas/ChangeNotice"), content_type = "text/event-stream",
        description = "changed events: all, runs, run:<id>, ticks, snapshot:<location>, node_status:<target>, and a keepalive event every 15 s. runs: a run was queued, started, ended or otherwise changed state; run:<id>: anything about that one run changed, its nodes and output included; a group run's members each have their own. Refetch REST on all/reconnect; no durable cursor. node_status carries version, previous_version and the changed states (empty when none changed), or full: refetch node states when full is set or previous_version is not the version held."),
        (status = 401, description = "Session rejected or person disabled"),
        (status = 403, description = "View does not cover every node of this target")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn subscribe_person<W: ChangeWatch>(
    (State(store), Extension(cache)): (State<ControlStore>, Extension<W::Cache>),
    (Extension(default_role), Extension(feed)): (
        Extension<DefaultRole>,
        Extension<ChangeFeed<W::Topic>>,
    ),
    (Extension(AuthenticatedPerson(principal_id, session_id)), Extension(context)): (
        Extension<AuthenticatedPerson>,
        Extension<AuditContext>,
    ),
    (Path((location_id, target)), headers): (Path<(Uuid, String)>, HeaderMap),
) -> Result<Response, ApiError> {
    let transaction = begin(&store, TransactionMode::Read).await?;
    let transaction = W::authorize_listing(
        transaction,
        (&context, principal_id),
        (location_id, &target),
        default_role,
    )
    .await?;
    commit(transaction).await?;
    let session = match session_id {
        Some(_) => Some(sensitive(session_credentials(&headers, feed.browser).0)?),
        None => None,
    };
    let subscriber = ChangeSubscriber::Person {
        principal_id,
        session,
        default_role,
    };
    stream_changes::<W>((store, cache), feed, subscriber, (location_id, target)).await
}

fn sensitive(value: &str) -> Result<HeaderValue, ControlError> {
    let mut value =
        HeaderValue::from_str(value).map_err(|error| ControlError::Invalid(error.to_string()))?;
    value.set_sensitive(true);
    Ok(value)
}

/// Node states load before the first event, so every state change after the first refetch is pushed.
async fn stream_changes<W: ChangeWatch>(
    (store, cache): (ControlStore, W::Cache),
    feed: ChangeFeed<W::Topic>,
    subscriber: ChangeSubscriber,
    (location_id, target): (Uuid, String),
) -> Result<Response, ApiError> {
    let receiver = feed.sender.subscribe();
    let (updates, watch) = W::watch(&cache, (location_id, &target)).await?;
    Ok(
        crate::api::main::transport::_stream_changes::stream_changes(
            (store, subscriber),
            (location_id, target),
            (receiver, feed.stopped),
            (updates, watch),
        ),
    )
}
