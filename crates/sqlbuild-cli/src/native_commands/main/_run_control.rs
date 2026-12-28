//! Supervise native API/scheduler roles together; a failed role stops its siblings.

use dagnet_server::health::models::ServerHealth;
use dagnet_server::scheduler::main::run_scheduler::run_scheduler;
use dagnet_server::scheduler::models::SchedulerState;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlPool;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::platform::main::installation::run_heartbeat::run_heartbeat;
use sqlbuild_orchestration::scheduler::models::ProjectScheduler;
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::native_commands::_helpers::command::decision::{
    control_api_settings, control_output, snapshot_files_days,
};
use dagnet_commands::server_config::main::control_address::control_address;
use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::api_standby::open_store_waiting;
use crate::native_commands::_helpers::location::api_start::start_api;
use crate::native_commands::_helpers::location::execution::{
    open_control_store, open_control_workers,
};
use crate::workers::types::Workers;
use dagnet_commands::argv::models::{Namespace, Stream};
use dagnet_commands::roles::main::control_roles::control_roles;
use dagnet_commands::roles::main::start_standby::start_standby;
use dagnet_commands::roles::main::supervise_control_roles::supervise_control_roles;
use dagnet_commands::server_config::main::read_publication_config::read_publication_config;
use sqlbuild_orchestration::api::main::serve_standby::serve_standby;
use sqlbuild_orchestration::snapshots::main::cache::snapshot_cache_summaries::snapshot_cache_summaries;

/// SQLBuild accepts `cli_session_minutes` but does not apply DagNet’s CLI idle timeout policy.
pub(crate) async fn run_control(
    namespace: &Namespace,
    standalone: bool,
) -> Result<(), ControlError> {
    let mut config = read_publication_config(namespace)?;
    config.server.cli_session_minutes = None;
    let address = control_address(namespace, standalone, &config.server)?;
    let (authentication, mut facts) = control_api_settings(namespace, standalone, &config)?;
    for (name, settings) in config.targets.take().unwrap_or_default() {
        if settings.allow_named_snapshots {
            return Err(ControlError::Invalid(
                "Named snapshots are not available for SQLBuild yet".into(),
            ));
        }
        let objects = dagnet_server::run_output::main::open_output_store::open_output_store(
            settings.artifact_store,
            None,
        )?;
        std::sync::Arc::make_mut(&mut facts.publication_targets).insert(
            name,
            dagnet_server::api::models::PublicationStore {
                objects,
                allow_named_snapshots: false,
            },
        );
    }
    let snapshot_files_days: u16 = snapshot_files_days(namespace, &config)?;
    let standby = match address {
        Some(address) => Some(
            start_standby(address, &facts.health, |listener, health, ended| {
                serve_standby(listener, health, async move {
                    drop(ended.await);
                })
            })
            .await?,
        ),
        None => None,
    };
    let pool: ControlPool = ControlPool::for_server(
        config.server.database_connections,
        config.launchers.max_workers(),
    );
    let store = match standby {
        Some(_) => open_store_waiting(namespace, &config.server, (&facts.health, pool)).await?,
        None => open_control_store(namespace, Some(&config.server), pool).await?,
    };
    let run_output = control_output(namespace, &config, (&store, &mut facts))?;
    let (workers, handoff) = open_control_workers(
        (&store, namespace),
        (&config.server, config.launchers),
        (facts.scheduler, snapshot_files_days),
    )
    .await?;
    facts.pool_caps = workers.pool_caps();
    let (mut tasks, stop) =
        control_roles(|shutdown| snapshot_cache_summaries(facts.snapshot_cache, shutdown));
    let shutdown = stop.subscribe();
    match standby {
        Some(standby) => {
            tasks = start_api(
                tasks,
                (standby, &store, &shutdown),
                (authentication, handoff, &facts),
                run_output,
            )
            .await?;
        }
        None => start_heartbeat(&mut tasks, (&store, &facts.health), shutdown.clone()),
    }
    if facts.scheduler {
        start_scheduler(
            &mut tasks,
            (store, facts.origin.clone(), facts.health.clone()),
            shutdown,
            workers,
        );
    }
    supervise_control_roles(tasks, stop, || {
        crate::dev_stop::main::stop_switch::stop_switch().kill_all()
    })
    .await
}

/// Check in as a server when no API runs, so the Servers list shows this process and its scheduler lease; with the API, platform maintenance checks in instead.
fn start_heartbeat(
    tasks: &mut JoinSet<Result<(), ControlError>>,
    (store, health): (&ControlStore, &ServerHealth),
    shutdown: watch::Receiver<bool>,
) {
    drop(write_output(&[(
        Stream::Stderr,
        "Starting server heartbeat...\n",
    )]));
    let (store, health) = (store.clone(), health.clone());
    tasks.spawn(async move { run_heartbeat(&store, &health, shutdown).await });
    drop(write_output(&[(
        Stream::Stderr,
        "Server heartbeat started\n",
    )]));
}

/// Start the scheduler, whose sensor events link runs under `origin`.
fn start_scheduler(
    tasks: &mut JoinSet<Result<(), ControlError>>,
    (store, origin, health): (ControlStore, Option<String>, ServerHealth),
    shutdown: watch::Receiver<bool>,
    workers: Workers,
) {
    drop(write_output(&[(Stream::Stderr, "Starting scheduler...\n")]));
    if workers.uses_container_api() {
        health.track_launcher();
    }
    tasks.spawn(async move {
        run_scheduler::<ProjectScheduler>(
            &store,
            SchedulerState::new(health.server_id())
                .with_origin(origin)
                .with_health(health),
            shutdown,
            workers,
        )
        .await
    });
    drop(write_output(&[(
        Stream::Stderr,
        "Scheduler loop started; leadership is lease-guarded\n",
    )]));
}
