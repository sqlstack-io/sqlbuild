//! What a location's warehouse sync does when a read or a delivery fails, and how a page is delivered.

use std::future::Future;
use std::time::Duration;

use dagnet_api::api::errors::ClientError;
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::models::{LocationWorkClient, WarehouseSyncFailure};
use sqlbuild_orchestration::warehouse_metadata::models::{
    WarehouseHistoryPage, WarehouseSyncResponse,
};
use tokio::time::Instant;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::{
    acknowledge_metadata_page, close_metadata_reader, finish_metadata_page, location_warning,
};
use crate::native_commands::_helpers::location::history_reconcile::{
    halt_for_older_server, hash_reconciled, load_held_hashes, older_server, remove_unseen,
    save_scan_token,
};
use crate::native_commands::_helpers::location::sync_report::{
    freeze_reporting_left_out, metadata_health, read_failure_line, report_metadata_health,
};
use crate::native_commands::constants::{METADATA_FAILURE_LIMIT, METADATA_POLL_SECONDS};
use crate::native_commands::models::{LocationMetadataSync, ReadFailure, ScanToken};
use dagnet_api::api::constants::API_REQUEST_TIMEOUT;
use dagnet_commands::argv::models::Stream;
use dagnet_commands::location::main::refuse_rejected_sign_in::refuse_rejected_sign_in;

/// A failed server call keeps progress and the exact pending page for a retry; a rejected sign-in stops the location. `delivering` names the page and attempt when the call was a page delivery.
pub(crate) fn retry_metadata(
    mut state: LocationMetadataSync,
    (error, delivering): (ClientError, Option<String>),
) -> Result<Option<LocationMetadataSync>, ControlError> {
    refuse_rejected_sign_in(&error)?;
    state.note_failure(chrono::Utc::now());
    state.next_at = Instant::now() + Duration::from_secs(METADATA_POLL_SECONDS);
    state.reader = None;
    let reason: String = if let Some(slow) = state.slow_server_reason(chrono::Utc::now()) {
        slow
    } else if refuses_shape(&error) {
        format!(
            "the control server is older than this location and refused its sync page; upgrade the server before its locations: {error}"
        )
    } else {
        failure_reason(&error)
    };
    let reason: String = delivering.map_or(reason.clone(), |page| format!("{page}: {reason}"));
    location_warning(
        "warehouse sync failed",
        format!("retrying in {METADATA_POLL_SECONDS}s: {reason}"),
    );
    drop(write_output(&[(
        Stream::Stderr,
        &format!(
            "Warehouse history sync incomplete: {reason}. Retaining progress and the exact pending page for retry.\n"
        ),
    )]));
    Ok(Some(state))
}

/// What a control server too slow to take a page answered: busy, or nothing before the request timed out. `None` for any other failure, including a server that can't be reached, which fails the delivery at once and ends a run of slow answers.
pub(crate) fn slow_answer(error: &ClientError) -> Option<String> {
    match error {
        ClientError::Busy { reason, .. } => Some(reason.clone()),
        ClientError::Transport(transport) if transport.is_timeout() && !transport.is_connect() => {
            Some(failure_reason(error))
        }
        _ => None,
    }
}

/// What a failed request to the control server met, in words: no connection, no answer within the request timeout, an answer that couldn't be read, a broken connection, each with its cause, or the server's answer.
pub(crate) fn failure_reason(error: &ClientError) -> String {
    let cause = |error: &reqwest::Error| -> String {
        std::iter::successors(Some(error as &dyn std::error::Error), |error| {
            error.source()
        })
        .last()
        .map_or_else(String::new, ToString::to_string)
    };
    match error {
        ClientError::Transport(error) if error.is_connect() => {
            format!("couldn't connect to the control server: {}", cause(error))
        }
        ClientError::Transport(error) if error.is_timeout() => format!(
            "the control server didn't answer within {} s",
            API_REQUEST_TIMEOUT.as_secs()
        ),
        ClientError::Transport(error) if error.is_decode() => {
            format!(
                "the control server's answer couldn't be read: {}",
                cause(error)
            )
        }
        ClientError::Transport(error) => {
            format!(
                "the connection to the control server failed: {}",
                cause(error)
            )
        }
        _ => error.to_string(),
    }
}

/// A server that can't read the page's shape, which only an older server than this location refuses.
fn refuses_shape(error: &ClientError) -> bool {
    matches!(
        error,
        ClientError::Rejected(reqwest::StatusCode::UNPROCESSABLE_ENTITY)
            | ClientError::Refused {
                status: reqwest::StatusCode::UNPROCESSABLE_ENTITY,
                ..
            }
    )
}

/// Report a failed read, then wait out a busy file, shrink the page, back off or stop the sync.
pub(crate) async fn failed_read(
    mut state: LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    (started, failure): (Instant, ReadFailure),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<LocationMetadataSync>, ControlError> {
    let busy: bool = failure == ReadFailure::Busy;
    let unreached: bool = failure.unreached();
    let slows: bool = !busy && state.slows((failure.page_size(), unreached));
    let stage = if busy {
        Some(WarehouseSyncFailure::Busy)
    } else {
        (!slows).then_some(WarehouseSyncFailure::Read)
    };
    let halts: bool = !busy && state.halts((failure.page_size(), unreached));
    tokio::select! {
        result = stopped => { result?; return Ok(None); },
        () = report_metadata_health(&state, (client, poll), (started, stage, Some((&failure, halts)))) => {},
    }
    if busy {
        state.next_at = Instant::now() + Duration::from_secs(METADATA_POLL_SECONDS);
        return Ok(Some(state));
    }
    let line: String = read_failure_line(&state, &failure);
    let shrinks: bool = !unreached && state.shrinks(failure.page_size());
    let outcome: String = match state.fail_read((failure.page_size(), unreached)) {
        Some(wait) if unreached => {
            location_warning(
                "warehouse unreachable",
                format!("retrying in {}s: {}", wait.as_secs(), failure.reason()),
            );
            format!(
                " Run history can't reach the warehouse; no compute ran. Retrying in {} s; this never stops the sync.\n",
                wait.as_secs()
            )
        }
        Some(wait) if shrinks => {
            if slows {
                location_warning(
                    "warehouse sync slow",
                    format!(
                        "retrying a smaller page in {}s: {}",
                        wait.as_secs(),
                        failure.reason()
                    ),
                );
            }
            format!(
                " Sync incomplete; retaining mirror and retrying a smaller page in {} s.\n",
                wait.as_secs()
            )
        }
        Some(wait) => {
            location_warning(
                "warehouse read failed",
                format!("retrying in {}s: {}", wait.as_secs(), failure.reason()),
            );
            format!(
                " Sync incomplete; retaining mirror and retrying in {} s.\n",
                wait.as_secs()
            )
        }
        None => {
            state = close_metadata_reader(state).await?;
            let resumes: &str = if state.defers_safety_sync() || state.safety_seconds == 0 {
                "after the next run, on request or after a publish"
            } else {
                "at the next safety sync, after the next run, on request or after a publish"
            };
            location_warning(
                "warehouse sync stopped",
                format!(
                    "{METADATA_FAILURE_LIMIT} failed reads in a row: {}; it resumes {resumes}",
                    failure.reason()
                ),
            );
            format!(
                " Synchronization stopped after {METADATA_FAILURE_LIMIT} failed reads in a row; it resumes {resumes}.\n"
            )
        }
    };
    drop(write_output(&[(
        Stream::Stderr,
        &format!("{line}{outcome}"),
    )]));
    Ok(Some(state))
}

/// Send the pending page and report its health; a failed delivery keeps the page for an exact retry, and a control server busy or too slow to answer is waited out, without reporting the sync failing, for `METADATA_SLOW_SERVER_FAILING_AFTER`. A failed delivery may have committed part of the page before its answer was lost, so its retry can find nothing left to apply: any failed delivery counts as applied, and the completed sync plans again.
pub(crate) async fn deliver_metadata_page(
    mut state: LocationMetadataSync,
    target: &str,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    (started, stopped): (Instant, impl Future<Output = Result<(), ControlError>>),
) -> Result<Option<LocationMetadataSync>, ControlError> {
    tokio::pin!(stopped);
    let holds_hashes: bool = state.held_hashes.is_some();
    let Some(pending) = state.pending.as_mut() else {
        return Ok(Some(state));
    };
    let last_page: bool = pending.batch.last_page;
    let nothing_to_send: bool = holds_hashes && pending.batch.records.is_empty() && !last_page;
    pending.deliveries += u32::from(!nothing_to_send);
    let attempt: u32 = pending.deliveries;
    let pending = &*pending;
    let records: usize = pending.batch.records.len();
    let page: String = format!(
        "{} page of {records} {}",
        pending.batch.kind.as_str().replace('_', " "),
        if records == 1 { "record" } else { "records" }
    );
    let response = if nothing_to_send {
        Ok(WarehouseSyncResponse {
            applied: false,
            mirrored_records: None,
        })
    } else {
        tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            response = client.sync_metadata(target, &pending.batch) => response,
        }
    };
    let response = match response {
        Ok(response) => {
            state.streak.slow_server = None;
            if !nothing_to_send {
                state.last_taken = Some((page, chrono::Utc::now() + state.server_offset));
            }
            response
        }
        Err(error) => {
            state.applied = true;
            let slow: Option<String> = slow_answer(&error);
            if slow.is_none() {
                state.streak.slow_server = None;
            }
            if let Some(reason) = slow
                && let Some(wait) = state.wait_out_slow_server(reason.clone(), chrono::Utc::now())
            {
                state.next_at = Instant::now() + wait;
                location_warning(
                    "control server slow",
                    format!(
                        "the {page} was not taken on attempt {attempt}: {reason}; sending it again in {} s",
                        wait.as_secs()
                    ),
                );
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!(
                        "Warehouse history sync waiting for a slow control server ({page}, attempt {attempt}): {reason}. Sending the same page again in {} s.\n",
                        wait.as_secs()
                    ),
                )]));
                return Ok(Some(state));
            }
            tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            () = metadata_health(&state, (client, poll), (started, Some(WarehouseSyncFailure::Delivery))) => {},
            }
            return retry_metadata(
                state,
                (
                    error,
                    Some(format!("delivering the {page}, attempt {attempt}")),
                ),
            );
        }
    };
    state.applied |= response.applied;
    state.progress.scan_mirrored = response.mirrored_records;
    if last_page {
        let removed = tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            removed = remove_unseen(&state, (client, poll), target) => removed,
        };
        match removed {
            Ok(removed) => state.applied |= removed,
            Err(error) if older_server(&error) => {
                return Ok(Some(halt_for_older_server(state, &error)));
            }
            Err(error) => {
                tokio::select! {
                    result = &mut stopped => { result?; return Ok(None); },
                    () = metadata_health(&state, (client, poll), (started, Some(WarehouseSyncFailure::Delivery))) => {},
                }
                return retry_metadata(state, (error, None));
            }
        }
    }
    tokio::select! {
        result = &mut stopped => { result?; return Ok(None); },
        () = metadata_health(&state, (client, poll), (started, None)) => {},
    }
    if state.pending.is_some() {
        state.note_delivered();
    }
    let index: usize = state.index;
    let recorded: Option<ScanToken> = state.change_tokens.get(&index).cloned();
    let state = acknowledge_metadata_page(state);
    if last_page && state.change_tokens.get(&index) != recorded.as_ref() {
        tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            saved = save_scan_token(&state, (client, poll), (target, index)) => saved?,
        }
    }
    finish_metadata_page(state, stopped).await
}

/// Freeze a page read from the warehouse for delivery, after loading the record hashes the server holds for its table before the first page of a reconciling read that compares them, unless the location stops first (`Ok(Err(None))`). `Ok(Err(outcome))` is what the sync returns now: halted for a server older than the location, or set to retry.
pub(crate) async fn freeze_reconciled_page(
    mut state: LocationMetadataSync,
    page: WarehouseHistoryPage,
    (target, client, poll): (&str, &LocationWorkClient, &LocationWorkPoll),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Result<LocationMetadataSync, Option<LocationMetadataSync>>, ControlError> {
    if hash_reconciled(&state) && state.held_hashes.is_none() && state.source_after.is_none() {
        tokio::pin!(stopped);
        let loaded = tokio::select! {
            result = &mut stopped => { result?; return Ok(Err(None)); },
            loaded = load_held_hashes(&state, (client, poll), target) => loaded,
        };
        match loaded {
            Ok(held) => {
                state.held_hashes = Some(held);
                state.seen_hashes.clear();
            }
            Err(error) if older_server(&error) => {
                return Ok(Err(Some(halt_for_older_server(state, &error))));
            }
            Err(error) => return retry_metadata(state, (error, None)).map(Err),
        }
    }
    freeze_reporting_left_out(state, page, poll).map(Ok)
}
