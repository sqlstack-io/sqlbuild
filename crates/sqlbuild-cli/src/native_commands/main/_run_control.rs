//! Supervise native API/scheduler roles together; a failed role stops its siblings.

use sqlbuild_orchestration::health::models::ServerHealth;
use sqlbuild_orchestration::platform::main::installation::run_heartbeat::run_heartbeat;
use sqlbuild_orchestration::scheduler::main::run_scheduler::run_scheduler;
use sqlbuild_orchestration::scheduler::models::SchedulerState;
use sqlbuild_orchestration::snapshots::main::cache::snapshot_cache_summaries::snapshot_cache_summaries;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::{ControlPool, ControlStore};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::argv::models::{Namespace, Stream};
use crate::native_commands::_helpers::command::decision::{
    control_address, control_api_settings, control_output, snapshot_files_days,
};
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::api_standby::{open_store_waiting, start_standby};
use crate::native_commands::_helpers::location::api_start::start_api;
use crate::native_commands::_helpers::location::execution::{
    open_control_store, open_control_workers,
};
use crate::native_commands::_helpers::location::shutdown::supervise_control_roles;
use crate::server_config::main::read_server_config::read_server_config;
use crate::workers::models::Workers;

pub(crate) async fn run_control(
    namespace: &Namespace,
    standalone: bool,
) -> Result<(), ControlError> {
    let config = read_server_config(namespace)?;
    let address = control_address(namespace, standalone, &config.server)?;
    let (authentication, mut facts) = control_api_settings(namespace, standalone, &config)?;
    let snapshot_files_days: u16 = snapshot_files_days(namespace, &config)?;
    let standby = match address {
        Some(address) => Some(start_standby(address, &facts.health).await?),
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
    let (stop, shutdown) = watch::channel(false);
    let mut tasks = JoinSet::new();
    let summaries = snapshot_cache_summaries(facts.snapshot_cache, shutdown.clone());
    tasks.spawn(async move {
        summaries.await;
        Ok(())
    });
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
    supervise_control_roles(tasks, stop).await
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
        run_scheduler(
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
