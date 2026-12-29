//! One native server owns migrations and all storage writes; locations and snapshot_files speak HTTP.

use sqlbuild_recall::records::models::ServerRequestFacts;

use crate::api::_helpers::authentication::configure::configure;
use crate::api::_helpers::resources::application::{application_router, development_application};
use crate::api::models::ServerFacts;
use crate::health::main::record_server_requests::record_server_requests;
use crate::runs::models::SqlRunHost;
use crate::runs::types::RunHandoff;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::main::identity::publish_group_roles::publish_group_roles;
use dagnet_server::api::models::ApiAuthentication;
use dagnet_server::api::models::GroupRole;
use dagnet_server::changes::types::ChangeMessage;
use dagnet_server::health::models::ServerHealth;
use dagnet_server::node_states::main::start_node_states::start_node_states;
use dagnet_server::process::main::background_roles::background_roles;
use dagnet_server::process::main::serve::serve;
use dagnet_store::store::errors::ControlError;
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
    let (node_states, refresh_node_states) = start_node_states::<SqlRunHost>(&store, &sender);
    let (application, liveness) = application_router(
        &store,
        (sender.clone(), stopped.clone()),
        (authentication_routes, recorded),
        (node_states, (images, planner), facts),
    );
    let probing = (health.clone(), stopped, liveness);
    let application = development_application(application, (development_scope, &health), address);
    serve(
        (listener, application),
        (ready, shutdown, stop),
        (recording, stop_recording),
        || {
            background_roles(
                (store.clone(), listener_changes, sender),
                probing,
                refresh_node_states,
                crate::platform::_helpers::health::observations::observe_cut_off,
            )
        },
    )
    .await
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
