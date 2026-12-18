//! Scoped invalidations, not a replayable event log or a second source of application data.

use std::time::Duration;

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, header};
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response, Sse};
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use futures_util::stream;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::api::_helpers::authentication::bearer::{bearer, require_location};
use crate::api::_helpers::authentication::password_transport::session_credentials;
use crate::api::constants::{
    CHANGE_PROBE_CHANNEL_PREFIX, CHANGE_RELISTEN_LONGEST, STREAM_BUFFERING_HEADER,
    STREAM_CACHE_CONTROL,
};
use crate::api::models::{ChangeFeed, ChangeNotice, ChangeStream, ChangeSubscriber};
use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::authorization::main::decisions::person_holds_target::person_holds_target;
use crate::authorization::models::{Action, DefaultRole};
use crate::changes::models::{ChangeMessage, ChangeTopic};
use crate::health::main::control_outage::control_outage;
use crate::node_states::main::watch_node_states::watch_node_states;
use crate::node_states::models::NodeStateCache;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::main::sessions::authenticate_session::authenticate_session;
use dagnet_auth::credentials::main::tokens::authenticate_token::authenticate_token;
use dagnet_auth::credentials::models::{
    AuditContext, AuthenticatedPerson, CredentialScope, SessionAccess, TokenIdentity,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::listen_changes::listen_changes;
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
        Some(_) => Some(sensitive(session_credentials(&headers).0)?),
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
    let state = ChangeStream {
        store,
        subscriber,
        location_id,
        target_hash: sha256_hex(target.as_bytes()),
        target,
        receiver,
        updates,
        _watch: watch,
        stopped: feed.stopped,
        keepalive: tokio::time::interval(Duration::from_secs(15)),
        initial: true,
    };
    let headers = [
        (header::CACHE_CONTROL, STREAM_CACHE_CONTROL),
        (HeaderName::from_static(STREAM_BUFFERING_HEADER), "no"),
    ];
    Ok((headers, Sse::new(stream::try_unfold(state, next_event))).into_response())
}

/// Whether the subscriber may still receive this stream, checked before every emission.
async fn still_authorized(state: &ChangeStream) -> Result<bool, ControlError> {
    let header = |value: &HeaderValue| {
        value
            .to_str()
            .map(str::to_owned)
            .map_err(|error| ControlError::Invalid(error.to_string()))
    };
    match &state.subscriber {
        ChangeSubscriber::Development => Ok(true),
        ChangeSubscriber::Location(token) => {
            let identity = authenticate_token(&state.store, &header(token)?).await?;
            Ok(identity.is_some_and(|identity| {
                identity.scope
                    == CredentialScope::Location {
                        location_id: state.location_id,
                    }
            }))
        }
        ChangeSubscriber::Person {
            principal_id,
            session,
            default_role,
        } => {
            if let Some(session) = session {
                let identity =
                    authenticate_session(&state.store, &header(session)?, SessionAccess::Read)
                        .await?;
                if identity.is_none_or(|identity| identity.principal_id != *principal_id) {
                    return Ok(false);
                }
            }
            person_holds_target(
                &state.store,
                *principal_id,
                (Action::View, state.location_id, &state.target),
                *default_role,
            )
            .await
        }
    }
}

/// Revalidate every emission, keeping unexpected storage failures as stream errors.
async fn next_event(
    mut state: ChangeStream,
) -> Result<Option<(Event, ChangeStream)>, ControlError> {
    loop {
        if *state.stopped.borrow() {
            return Ok(None);
        }
        let message = if std::mem::take(&mut state.initial) {
            Some(ChangeMessage::Resync)
        } else {
            tokio::select! {
                _ = state.stopped.changed() => return Ok(None),
                _ = state.keepalive.tick() => None,
                message = state.receiver.recv() => match message {
                    Ok(message) => Some(message),
                    Err(broadcast::error::RecvError::Lagged(_)) => Some(ChangeMessage::Resync),
                    Err(broadcast::error::RecvError::Closed) => return Ok(None),
                },
                update = state.updates.recv() => match update {
                    Ok(update) if update.location_id == state.location_id && update.target_hash == state.target_hash => {
                        if !still_authorized(&state).await? {
                            return Ok(None);
                        }
                        let event = Event::default().event("changed").data(&*update.data);
                        return Ok(Some((event, state)));
                    }
                    Ok(_) => continue,
                    Err(broadcast::error::RecvError::Lagged(_)) => Some(ChangeMessage::Resync),
                    Err(broadcast::error::RecvError::Closed) => return Ok(None),
                },
            }
        };
        let keepalive = message.is_none();
        let topic = match message {
            Some(ChangeMessage::Changed {
                location_id,
                target_hash,
                topic,
            }) => {
                if location_id != state.location_id || target_hash != state.target_hash {
                    continue;
                }
                let person = matches!(state.subscriber, ChangeSubscriber::Person { .. });
                let people_only = matches!(
                    topic,
                    ChangeTopic::LocationHealth | ChangeTopic::WarehouseSync
                );
                let locations_only = topic == ChangeTopic::LocationWork;
                if (person && locations_only) || (!person && people_only) {
                    continue;
                }
                match topic {
                    ChangeTopic::Runs => Some("runs".into()),
                    ChangeTopic::Run(id) => Some(format!("run:{id}")),
                    ChangeTopic::Ticks => Some("ticks".into()),
                    ChangeTopic::Snapshot => Some(format!("snapshot:{}", state.location_id)),
                    ChangeTopic::LocationHealth => {
                        Some(format!("location_health:{}", state.location_id))
                    }
                    ChangeTopic::WarehouseSync => {
                        Some(format!("warehouse_sync:{}", state.location_id))
                    }
                    ChangeTopic::LocationWork => Some("location_work".into()),
                    ChangeTopic::NodeStatus => continue,
                }
            }
            Some(ChangeMessage::Resync) => Some("all".into()),
            Some(ChangeMessage::CredentialsChanged) | None => None,
        };
        if !still_authorized(&state).await? {
            return Ok(None);
        }
        if let Some(topic) = topic {
            let event = Event::default()
                .event("changed")
                .json_data(ChangeNotice {
                    topic,
                    version: None,
                    previous_version: None,
                    states: None,
                    full: None,
                })
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            return Ok(Some((event, state)));
        }
        if keepalive {
            return Ok(Some((
                Event::default().event("keepalive").data("{}"),
                state,
            )));
        }
    }
}

/// Relays committed changes from PostgreSQL LISTEN to subscribers, and never ends the server: a session that misses its own probe within `probe`'s deadline, an unreadable notification and a failed session each lead to a resync, and a failed session is replaced after a backoff.
pub(crate) async fn relay(
    store: ControlStore,
    (mut listener, sender): (
        Option<sqlx_postgres::PgListener>,
        broadcast::Sender<ChangeMessage>,
    ),
    probe: (Duration, Duration),
) -> Result<(), ControlError> {
    let ControlStore::Postgres(pool) = store else {
        return std::future::pending().await;
    };
    let mut failures: u32 = 0;
    loop {
        let active = match listener.take() {
            Some(active) => active,
            None => {
                tokio::time::sleep(
                    Duration::from_secs(1u64 << failures.min(5)).min(CHANGE_RELISTEN_LONGEST),
                )
                .await;
                match listen_changes((&pool, pool.host.prefix)).await {
                    Ok(active) => {
                        let _ = sender.send(ChangeMessage::Resync);
                        active
                    }
                    Err(error) => {
                        if !control_outage(&error) {
                            eprintln!("Change notifications could not listen again: {error}");
                        }
                        failures = failures.saturating_add(1);
                        continue;
                    }
                }
            }
        };
        let (received, ended) = watch_listener(&pool, (active, &sender), probe).await;
        if let Some(reason) = ended {
            eprintln!("Change notifications are listening again because {reason}");
        }
        failures = if received {
            0
        } else {
            failures.saturating_add(1)
        };
    }
}

/// Relays `listener`'s notifications until it must be replaced: whether it received any, and why it ended when that is worth logging. The pending receive owns the listener, so it is never cancelled mid-message.
async fn watch_listener(
    pool: &sqlx_postgres::PgPool,
    (listener, sender): (sqlx_postgres::PgListener, &broadcast::Sender<ChangeMessage>),
    (interval, deadline): (Duration, Duration),
) -> (bool, Option<String>) {
    let mut pending = Box::pin(next_notification(listener));
    let mut probes = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
    probes.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut awaiting: Option<tokio::time::Instant> = None;
    let mut received = false;
    loop {
        let missed = async {
            match awaiting {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            (listener, notification) = &mut pending => match notification {
                Ok(Some(notification)) => {
                    pending = Box::pin(next_notification(listener));
                    awaiting = None;
                    received = true;
                    if notification.channel().starts_with(CHANGE_PROBE_CHANNEL_PREFIX) {
                        continue;
                    }
                    let message = serde_json::from_str(notification.payload()).unwrap_or_else(|error| {
                        eprintln!("Change notifications skipped a notification this server can't read, and observers refetch: {error}");
                        ChangeMessage::Resync
                    });
                    let _ = sender.send(message);
                }
                Ok(None) => {
                    pending = Box::pin(next_notification(listener));
                    let _ = sender.send(ChangeMessage::Resync);
                }
                Err(error) => {
                    let error = ControlError::Database(error);
                    return (
                        received,
                        (!control_outage(&error)).then(|| format!("the session failed: {error}")),
                    );
                }
            },
            _ = probes.tick(), if awaiting.is_none() => {
                if send_probe(pool, deadline).await {
                    awaiting = Some(tokio::time::Instant::now() + deadline);
                }
            }
            () = missed => {
                let _ = sender.send(ChangeMessage::Resync);
                return (
                    received,
                    Some(format!("the session missed its own notification for {} s", deadline.as_secs())),
                );
            }
        }
    }
}

/// `listener`'s next notification, or `None` when its session was lost and opens again, with the listener handed back.
async fn next_notification(
    mut listener: sqlx_postgres::PgListener,
) -> (
    sqlx_postgres::PgListener,
    Result<Option<sqlx_postgres::PgNotification>, sqlx_core::Error>,
) {
    let notification = listener.try_recv().await;
    (listener, notification)
}

/// Whether the change relay's liveness notification was sent within `deadline`; an unsent probe says nothing about the LISTEN session.
async fn send_probe(pool: &sqlx_postgres::PgPool, deadline: Duration) -> bool {
    matches!(
        tokio::time::timeout(
            deadline,
            sqlx_core::query::query(
                "SELECT pg_notify('sqb_changes_probe_' || md5(current_schema()), '')"
            )
            .execute(pool),
        )
        .await,
        Ok(Ok(_))
    )
}
