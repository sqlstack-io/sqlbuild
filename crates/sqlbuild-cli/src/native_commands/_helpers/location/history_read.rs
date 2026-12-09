//! One page of warehouse history from the location's reader, reconnecting once when the warehouse refuses its credentials.

use std::future::Future;
use std::path::Path;
use std::time::{Duration, Instant};

use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::warehouse_metadata::models::{
    WarehouseHistoryFailure, WarehouseHistoryPage,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

use crate::argv::models::Stream;
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::env_reload::reload_env_file;
use crate::native_commands::_helpers::location::execution::{
    history_request, open_location_runtime, stop_location_runtime,
};
use crate::native_commands::_helpers::location::sync_report::{page_line, read_timeout_seconds};
use crate::native_commands::constants::{AUTHENTICATION_FAILURE_MESSAGES, METADATA_REPLY_BYTES};
use crate::native_commands::models::{
    LocationCompiler, LocationMetadataSync, LocationServe, MetadataReply, ReadFailure,
};

/// An outer absence means shutdown; an inner error is a failed read, including a page slower than its limit.
pub(crate) async fn read_metadata_page(
    (options, script, page_seconds): (&LocationServe, &Path, u64),
    mut state: LocationMetadataSync,
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<
    Option<(
        LocationMetadataSync,
        Result<WarehouseHistoryPage, ReadFailure>,
    )>,
    ControlError,
> {
    if let Some(statistics) = &state.statistics
        && statistics.names.is_empty()
    {
        let page = WarehouseHistoryPage {
            records: Vec::new(),
            next_after: statistics.next_after.map(|id| vec![Some(id.to_string())]),
            change_token: None,
            unchanged: false,
            skipped_relations: Vec::new(),
            work_relations: Vec::new(),
        };
        return Ok(Some((state, Ok(page))));
    }
    let request = history_request(&state)?;
    tokio::pin!(stopped);
    let mut reconnected: bool = false;
    loop {
        if state.reader.is_none() {
            reload_env_file(options);
        }
        let Some((read_state, read)) = read_with_reader(
            (options, script, page_seconds),
            state,
            (request.clone(), stopped.as_mut()),
        )
        .await?
        else {
            return Ok(None);
        };
        state = read_state;
        if !reconnected
            && let Err(ReadFailure::Read(failure)) = &read
            && authentication_failed(&failure.reason)
        {
            reconnected = true;
            stop_location_runtime(state.reader.take()).await?;
            drop(write_output(&[(
                Stream::Stderr,
                "Warehouse authentication failed; reading the env file again and reconnecting once.\n",
            )]));
            continue;
        }
        return Ok(Some((state, read)));
    }
}

/// Whether a failed read's message is the warehouse refusing the credentials.
fn authentication_failed(reason: &str) -> bool {
    let reason: String = reason.to_ascii_lowercase();
    AUTHENTICATION_FAILURE_MESSAGES
        .iter()
        .any(|fragment| reason.contains(fragment))
}

/// One page read with the sync's reader, opening one when it has none; `None` means shutdown.
async fn read_with_reader(
    (options, script, page_seconds): (&LocationServe, &Path, u64),
    mut state: LocationMetadataSync,
    (request, stopped): (Vec<u8>, impl Future<Output = Result<(), ControlError>>),
) -> Result<
    Option<(
        LocationMetadataSync,
        Result<WarehouseHistoryPage, ReadFailure>,
    )>,
    ControlError,
> {
    let reader = match state.reader.take() {
        Some(reader) => reader,
        None => match open_location_runtime(options, script, Vec::new()) {
            Ok(reader) => reader,
            Err(error) => {
                let failure = ReadFailure::ReaderStart(error.to_string());
                return Ok(Some((state, Err(failure))));
            }
        },
    };
    let seconds = read_timeout_seconds(&state, page_seconds);
    let started = Instant::now();
    let read = tokio::select! {
        result = stopped => {
            result?;
            return Ok(None);
        },
        result = tokio::time::timeout(
            Duration::from_secs(seconds),
            exchange_metadata_read(reader, request),
        ) => match result {
            Ok((reader, Ok(MetadataReply::Page(page, bytes)))) => {
                state.reader = Some(reader);
                state.failed_reads = 0;
                let line = page_line(&state, (page.records.len() as u64, bytes), started.elapsed());
                drop(write_output(&[(Stream::Stderr, &line)]));
                Ok(page)
            }
            Ok((reader, Ok(MetadataReply::Busy))) => {
                state.reader = Some(reader);
                Err(ReadFailure::Busy)
            }
            Ok((reader, Ok(MetadataReply::Failed(failure)))) => {
                state.reader = Some(reader);
                Err(ReadFailure::Read(failure))
            }
            Ok((reader, Err(failure))) => {
                stop_location_runtime(Some(reader)).await?;
                Err(ReadFailure::Read(failure))
            }
            Err(_) => Err(ReadFailure::TimedOut(seconds)),
        },
    };
    Ok(Some((state, read)))
}

/// A reply too long, or a reader gone and likely killed for memory, may fit a smaller page.
async fn exchange_metadata_read(
    mut reader: LocationCompiler,
    request: Vec<u8>,
) -> (
    LocationCompiler,
    Result<MetadataReply, WarehouseHistoryFailure>,
) {
    let failed = |reason: &str, page_size| WarehouseHistoryFailure {
        reason: reason.into(),
        page_size,
        connection: false,
    };
    let result = async {
        let written: std::io::Result<()> = async {
            reader.stdin.write_all(&request).await?;
            reader.stdin.write_all(b"\n").await?;
            reader.stdin.flush().await
        }
        .await;
        written.map_err(|error| failed(&error.to_string(), false))?;
        let mut line = String::new();
        let read = (&mut reader.stdout)
            .take(METADATA_REPLY_BYTES + 1)
            .read_line(&mut line)
            .await
            .map_err(|error| failed(&error.to_string(), false))?;
        if read == 0 {
            return Err(failed(
                "location metadata reader exited before replying",
                true,
            ));
        }
        if read as u64 > METADATA_REPLY_BYTES || !line.ends_with('\n') {
            return Err(failed("location reply exceeds its byte limit", true));
        }
        let reply: serde_json::Value =
            serde_json::from_str(&line).map_err(|_| failed("invalid location reply", false))?;
        if reply.get("busy") == Some(&serde_json::Value::Bool(true)) {
            return Ok(MetadataReply::Busy);
        }
        if let Some(failure) = reply.get("failed") {
            return serde_json::from_value(failure.clone())
                .map(MetadataReply::Failed)
                .map_err(|_| failed("invalid location reply", false));
        }
        serde_json::from_value(reply)
            .map(|page| MetadataReply::Page(page, read as u64))
            .map_err(|_| failed("invalid location reply", false))
    }
    .await;
    (reader, result)
}
