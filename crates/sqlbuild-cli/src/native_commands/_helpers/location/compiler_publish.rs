//! One publication through the warm interpreter: the `publishing` health it reports while the runtime sends, and the discovered sets it reports after.

use dagnet_store::store::errors::ControlError;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_orchestration::platform::constants::PUBLISH_PROGRESS_KEY;
use sqlbuild_orchestration::platform::models::LocationHealth;
use std::path::Path;
use std::sync::{Arc, PoisonError};
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::native_commands::_helpers::location::compiler_discovery::discovered;
use crate::native_commands::_helpers::location::compiler_restart::restarted_for_changes;
use crate::native_commands::_helpers::location::discovery_state::LocationDiscovery;
use crate::native_commands::_helpers::location::execution::{
    exchange_reply, open_location_runtime, report_location_health, stop_location_runtime,
};
use crate::native_commands::_helpers::location::published_sets::PUBLISHED_SETS;
use crate::native_commands::models::{
    LocationCompileRequest, LocationCompiler, LocationLoad, LocationServe,
};
use crate::native_commands::types::DiscoveryControls;

/// Publish one generation; false when its requester stopped waiting, which only shutdown does.
pub(crate) async fn publish(
    (options, script): (&LocationServe, &Path),
    compiler: Option<LocationCompiler>,
    (mut request, before): (LocationCompileRequest, &[PathStamp]),
    (discovery, (republish, (bearer, session_id))): (&mut LocationDiscovery, DiscoveryControls<'_>),
) -> Result<(Option<LocationCompiler>, bool), ControlError> {
    let compiler: Option<LocationCompiler> =
        restarted_for_changes(options, compiler, &request.python_sources).await?;
    let publication = discovery.publish_request(
        request.generation,
        (before, &request.python_sources),
        republish.borrow().rediscovers,
    );
    let mut active = match compiler {
        Some(active) => active,
        None => open_location_runtime(options, script, request.python_sources.clone())?,
    };
    let session = (bearer, session_id);
    let generation: i64 = request.generation;
    let (publishing, mut sending) = mpsc::unbounded_channel();
    let result = {
        let exchange = exchange_reply::<LocationLoad>(
            &mut active,
            &publication,
            (
                "publication record",
                Some((PUBLISH_PROGRESS_KEY, &publishing)),
            ),
        );
        tokio::pin!(exchange);
        loop {
            tokio::select! {
                _ = request.reply.closed() => break None,
                result = &mut exchange => break Some(result),
                Some(_) = sending.recv() => {
                    let health = LocationHealth::Publishing { generation };
                    tokio::select! {
                        _ = request.reply.closed() => break None,
                        () = report_location_health(options, bearer, session_id, health) => {}
                    }
                }
            }
        }
    };
    let Some(result) = result else {
        return Ok((Some(active), false));
    };
    if let Ok(load) = &result {
        let generation = load
            .published
            .as_ref()
            .map_or(request.generation, |published| published.record.generation);
        discovered(options, session, (generation, load, &*discovery)).await;
        discovery.published(load, Instant::now());
        if load.published.is_some() {
            *PUBLISHED_SETS
                .lock()
                .unwrap_or_else(PoisonError::into_inner) =
                Some((generation, Arc::new(load.discovered.clone())));
        }
    }
    let failed = result.is_err();
    let _ = request
        .reply
        .send(result.map_err(|error| error.to_string()));
    if failed {
        stop_location_runtime(Some(active)).await?;
        return Ok((None, true));
    }
    Ok((Some(active), true))
}
