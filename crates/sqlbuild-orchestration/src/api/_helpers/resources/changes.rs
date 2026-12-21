//! Scoped invalidations, not a replayable event log or a second source of application data.

use dagnet_server::api::main::machine::bearer::bearer;
use dagnet_server::api::main::machine::require_location::require_location;

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::Response;
use uuid::Uuid;

use crate::api::constants::BROWSER_NAMES;
use crate::api::models::{ChangeFeed, ChangeNotice};
use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::authorization::main::decisions::person_holds_target::person_holds_target;
use crate::authorization::models::Action;
use crate::changes::models::ChangeTopic;
use crate::node_states::main::watch_node_states::watch_node_states;
use crate::node_states::models::NodeStateCache;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson, TokenIdentity};
use dagnet_server::api::main::browser::session_credentials::session_credentials;
use dagnet_server::api::models::ChangeSubscriber;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/changes",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = ChangeNotice, content_type = "text/event-stream",
        description = "changed events: all, runs, run:<id>, ticks, snapshot:<location>, node_status:<target>, location_work (work was queued for this location), and a keepalive event every 15 s. Refetch REST on all/reconnect; no durable cursor. node_status carries version, previous_version and the changed states (empty when none changed), or full: refetch node states when full is set or previous_version is not the version held."),
        (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized")), security(("bearer" = [])))]
pub(crate) async fn subscribe(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(feed), Extension(cache)): (
        Extension<TokenIdentity>,
        Extension<ChangeFeed>,
        Extension<NodeStateCache>,
    ),
    Path((location_id, target)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    require_location(&identity, location_id)?;
    let subscriber = if identity.token_id.is_nil() {
        ChangeSubscriber::Development
    } else {
        ChangeSubscriber::Location(sensitive(bearer(&headers)?)?)
    };
    stream_changes((store, cache), feed, subscriber, (location_id, target)).await
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/changes",
    operation_id = "subscribeChanges",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = ChangeNotice, content_type = "text/event-stream",
        description = "changed events: all, runs, run:<id>, ticks, snapshot:<location>, node_status:<target>, and a keepalive event every 15 s. runs: a run was queued, started, ended or otherwise changed state; run:<id>: anything about that one run changed, its nodes and output included; a group run's members each have their own. Refetch REST on all/reconnect; no durable cursor. node_status carries version, previous_version and the changed states (empty when none changed), or full: refetch node states when full is set or previous_version is not the version held."),
        (status = 401, description = "Session rejected or person disabled"),
        (status = 403, description = "View does not cover every node of this target")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn subscribe_person(
    (State(store), Extension(cache)): (State<ControlStore>, Extension<NodeStateCache>),
    (Extension(default_role), Extension(feed)): (Extension<DefaultRole>, Extension<ChangeFeed>),
    (Extension(AuthenticatedPerson(principal_id, session_id)), Extension(context)): (
        Extension<AuthenticatedPerson>,
        Extension<AuditContext>,
    ),
    (Path((location_id, target)), headers): (Path<(Uuid, String)>, HeaderMap),
) -> Result<Response, ApiError> {
    let transaction = begin(&store, TransactionMode::Read).await?;
    let (transaction, _) = authorize_listing(
        transaction,
        (&context, principal_id),
        (location_id, &target),
        default_role,
    )
    .await?;
    commit(transaction).await?;
    let session = match session_id {
        Some(_) => Some(sensitive(session_credentials(&headers, BROWSER_NAMES).0)?),
        None => None,
    };
    let subscriber = ChangeSubscriber::Person {
        principal_id,
        session,
        default_role,
    };
    stream_changes((store, cache), feed, subscriber, (location_id, target)).await
}

fn sensitive(value: &str) -> Result<HeaderValue, ControlError> {
    let mut value =
        HeaderValue::from_str(value).map_err(|error| ControlError::Invalid(error.to_string()))?;
    value.set_sensitive(true);
    Ok(value)
}

/// Node states load before the first event, so every state change after the first refetch is pushed.
async fn stream_changes(
    (store, cache): (ControlStore, NodeStateCache),
    feed: ChangeFeed,
    subscriber: ChangeSubscriber,
    (location_id, target): (Uuid, String),
) -> Result<Response, ApiError> {
    let receiver = feed.sender.subscribe();
    let (updates, watch) = watch_node_states(&cache, (location_id, &target)).await?;
    Ok(
        dagnet_server::api::main::transport::stream_changes::stream_changes(
            (store, subscriber),
            (location_id, target),
            (receiver, feed.stopped),
            (updates, watch),
        ),
    )
}

impl dagnet_server::api::types::ChangeWatch for crate::node_states::models::NodeStatesWatch {
    type Topic = ChangeTopic;
    fn visible_topic(topic: ChangeTopic, location_id: Uuid, person: bool) -> Option<String> {
        let people_only = matches!(
            topic,
            ChangeTopic::LocationHealth | ChangeTopic::WarehouseSync
        );
        let locations_only = topic == ChangeTopic::LocationWork;
        if (person && locations_only) || (!person && people_only) {
            return None;
        }
        match topic {
            ChangeTopic::Runs => Some("runs".into()),
            ChangeTopic::Run(id) => Some(format!("run:{id}")),
            ChangeTopic::Ticks => Some("ticks".into()),
            ChangeTopic::Snapshot => Some(format!("snapshot:{location_id}")),
            ChangeTopic::LocationHealth => Some(format!("location_health:{location_id}")),
            ChangeTopic::WarehouseSync => Some(format!("warehouse_sync:{location_id}")),
            ChangeTopic::LocationWork => Some("location_work".into()),
            ChangeTopic::NodeStatus => None,
        }
    }
    async fn holds_view(
        store: &ControlStore,
        principal: Uuid,
        (location_id, target): (Uuid, &str),
        role: DefaultRole,
    ) -> Result<bool, ControlError> {
        person_holds_target(store, principal, (Action::View, location_id, target), role).await
    }
}
