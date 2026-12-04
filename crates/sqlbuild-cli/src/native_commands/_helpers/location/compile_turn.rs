//! One compile turn of a serving location: the next generation number, its compile, and what settles it.

use std::future::Future;
use std::path::Path;

use sqlbuild_orchestration::dev_events::main::dev_event_line::dev_event_line;
use sqlbuild_orchestration::dev_events::models::DevEvent;
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::{mpsc, watch};

use crate::argv::models::Stream;
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::execution::{
    compile_next_generation, finish_compile,
};
use crate::native_commands::_helpers::location::lookup_failure::failed_lookup;
use crate::native_commands::constants::REPUBLISH_COMPILING_STEP;
use crate::native_commands::models::{
    DevControlState, LocationRuntimeRequest, LocationServe, LocationWatch,
};
use crate::native_commands::types::{CompileState, LocationSession};

/// Compile the next generation and settle it, with the generation it published; `None` when stopped. A failed lookup retries in 5 seconds and reports a failed load at the third in a row; it and a failed generation forget the published digest, so the next compile publishes.
pub(crate) async fn compile_turn(
    ((options, script), (bearer, client, poll), requests): (
        (&LocationServe, &Path),
        LocationSession<'_>,
        &mpsc::Sender<LocationRuntimeRequest>,
    ),
    ((mut watch, metadata, deferred_sync), compiled_inputs): CompileState,
    (controls, stopped): (
        &mut watch::Receiver<DevControlState>,
        impl Future<Output = Result<(), ControlError>>,
    ),
) -> Result<Option<(CompileState, Option<i64>)>, ControlError> {
    tokio::pin!(stopped);
    if let Some(pings) = watch
        .republish
        .as_ref()
        .and_then(|owed| owed.pings.as_ref())
    {
        pings.set_step(REPUBLISH_COMPILING_STEP);
    }
    let unchanged_digest: Option<String> = watch
        .published
        .as_ref()
        .filter(|_| watch.edited && watch.republish.is_none())
        .map(|(_, digest)| digest.clone());
    let Some((next_compile, metadata, compiled_inputs)) = compile_next_generation(
        ((options, bearer), requests, unchanged_digest),
        (metadata, compiled_inputs, &watch.observed.0),
        stopped.as_mut(),
    )
    .await?
    else {
        return Ok(None);
    };
    let (load, generation) = match next_compile {
        Ok(next) => next,
        Err(error) => {
            watch.published = None;
            let retried: Option<LocationWatch> =
                failed_lookup(options, (bearer, poll.session_id), (&error, watch), stopped).await?;
            return Ok(
                retried.map(|watch| (((watch, metadata, deferred_sync), compiled_inputs), None))
            );
        }
    };
    watch.lookups.answered(generation);
    let Some(load) = load else {
        let current: Option<i64> = watch.published.as_ref().map(|(published, _)| *published);
        let generation: i64 = current.unwrap_or_default();
        let (stream, line): (Stream, String) = if options.dev_events {
            (
                Stream::Stdout,
                dev_event_line(&DevEvent::Unchanged { generation }),
            )
        } else {
            (
                Stream::Stderr,
                format!(
                    "Changed inputs compiled to the published generation {generation}; nothing was published.\n"
                ),
            )
        };
        drop(write_output(&[(stream, &line)]));
        return Ok(Some((
            ((watch, metadata, deferred_sync), compiled_inputs),
            current,
        )));
    };
    let published: Option<i64> = match &load {
        Ok(loaded) => {
            watch.published = Some((generation, loaded.digest.clone()));
            Some(generation)
        }
        Err(_) => {
            watch.published = None;
            None
        }
    };
    let settled = finish_compile(
        (options, script, ((bearer, poll.session_id), client)),
        (load, generation),
        (watch, metadata, deferred_sync),
        (controls, stopped.as_mut()),
    )
    .await?;
    Ok(settled.map(|(watch, metadata, deferred_sync)| {
        (
            ((watch, metadata, deferred_sync), compiled_inputs),
            published,
        )
    }))
}
