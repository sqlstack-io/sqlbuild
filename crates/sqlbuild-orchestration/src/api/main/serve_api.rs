//! One native server owns migrations and all storage writes; locations and workers speak HTTP.

use sqlbuild_recall::records::models::ServerRequestFacts;

use crate::api::_helpers::authentication::configure::configure;
use crate::api::_helpers::resources::application::{application_router, development_application};
use crate::api::constants::{CHANGE_PROBE_DEADLINE, CHANGE_PROBE_INTERVAL};
use crate::api::models::ServerFacts;
use crate::authorization::main::roles::publish_group_roles::publish_group_roles;
use crate::changes::models::ChangeMessage;
use crate::health::main::drain_server_requests::drain_server_requests;
use crate::health::main::probe_control_database::probe_control_database;
use crate::health::main::record_server_requests::record_server_requests;
use crate::health::models::ServerHealth;
use crate::node_states::main::start_node_states::start_node_states;
use crate::runs::types::RunHandoff;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::ApiAuthentication;
use dagnet_server::api::models::GroupRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::relay_changes::relay_changes;
use dagnet_store::store::main::subscribe_changes::subscribe_changes;
use dagnet_store::store::models::ControlStore;

pub async fn serve_api(
    store: ControlStore,
    listener: tokio::net::TcpListener,
    (authentication, (images, planner), facts): (ApiAuthentication, RunHandoff, ServerFacts),
    (ready, shutdown): (
        impl FnOnce() + Send + 'static,
        impl Future<Output = ()> + Send + 'static,
    ),
) -> Result<(), ControlError> {
    let address = listener.local_addr()?;
    let (development_scope, authentication_routes, group_roles) = configure(
        &store,
        (
            authentication,
            (facts.anonymous_republish.clone(), facts.anonymous_run_reads),
        ),
        address,
    )
    .await?;
    let health = facts.health.clone();
    let (recorded, (recording, stop_recording)) =
        prepare_store(&store, &group_roles, &health).await?;
    let (sender, listener_changes) = subscribe_changes::<ChangeMessage>(&store).await?;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let (node_states, refresh_node_states) = start_node_states(&store, &sender);
    let (application, liveness) = application_router(
        &store,
        (sender.clone(), stopped.clone()),
        (authentication_routes, recorded),
        (node_states, (images, planner), facts),
    );
    let probing = (health.clone(), stopped, liveness);
    let application = development_application(application, (development_scope, &health), address);
    let server = axum::serve(
        listener,
        application.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.await;
        stop.send_replace(true);
    });
    let mut writer = tokio::task::JoinSet::new();
    writer.spawn(recording);
    let recording = (writer, stop_recording);
    let mut roles = background_roles(
        (store.clone(), listener_changes, sender),
        (refresh_node_states, probing),
    );
    ready();
    let served = async {
        tokio::select! {
            result = async { server.await } => { result?; Ok(()) },
            Some(ended) = roles.join_next() => ended?,
        }
    }
    .await;
    drain_server_requests(recording).await;
    served
}

/// The change relay, the node-states refresh and the database probe, each its own task, so none can stop the accept loop's task from accepting; dropping the set stops them.
fn background_roles(
    (store, listener_changes, sender): (
        ControlStore,
        Option<sqlx_postgres::PgListener>,
        tokio::sync::broadcast::Sender<crate::changes::models::ChangeMessage>,
    ),
    (refresh_node_states, (health, stopped, liveness)): (
        impl Future<Output = ()> + Send + 'static,
        (
            ServerHealth,
            tokio::sync::watch::Receiver<bool>,
            crate::liveness::models::Liveness,
        ),
    ),
) -> tokio::task::JoinSet<Result<(), ControlError>> {
    let probe = probe_control_database(liveness, health.clone(), stopped.clone());
    let mut roles = tokio::task::JoinSet::new();
    let reporting = store.clone();
    roles.spawn(async move {
        let mut stopped = stopped;
        while !*stopped.borrow() {
            if let Err(error) =
                crate::platform::main::health::report_session_cut_offs::report_session_cut_offs(
                    &reporting, &health,
                )
                .await
                && let Some(cause) = dagnet_store::causes::main::control_cause::control_cause(
                    &error,
                    (&Default::default(), false),
                )
            {
                dagnet_store::causes::main::log_cause::log_cause(None, &health.locate(cause));
            }
            tokio::select! {
                () = tokio::time::sleep(crate::health::constants::HEALTH_PROBE_INTERVAL) => {},
                changed = stopped.changed() => if changed.is_err() { break },
            }
        }
        Ok(())
    });
    roles.spawn(relay_changes(
        store,
        (listener_changes, sender),
        (
            (CHANGE_PROBE_INTERVAL, CHANGE_PROBE_DEADLINE),
            ChangeMessage::Resync,
        ),
    ));
    roles.spawn(async move {
        refresh_node_states.await;
        Ok(())
    });
    roles.spawn(async move {
        probe.await;
        Ok(())
    });
    roles
}

/// Migrate `store` and publish the group roles, then attach it to health, which records the server's requests into it through the returned queue, writer and the writer's stop switch.
async fn prepare_store(
    store: &ControlStore,
    group_roles: &[GroupRole],
    health: &ServerHealth,
) -> Result<
    (
        tokio::sync::mpsc::Sender<ServerRequestFacts>,
        (
            impl Future<Output = ()> + Send + 'static,
            tokio::sync::watch::Sender<bool>,
        ),
    ),
    ControlError,
> {
    migrate_store(store).await?;
    publish_group_roles(store, group_roles).await?;
    health.attach_store(store);
    health.control_succeeded(chrono::Utc::now());
    Ok(record_server_requests(store.clone(), health.clone()))
}
