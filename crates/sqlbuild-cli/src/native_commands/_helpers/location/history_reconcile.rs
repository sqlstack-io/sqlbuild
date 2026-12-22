//! A reconciling read of a state table sends only the records its server lacks and then names the ones the table no longer holds, and the change tokens that let a read skip an unchanged table live on the server, so a restarted location still skips them.

use std::collections::HashSet;

use dagnet_api::api::errors::ClientError;
use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::models::LocationWorkClient;
use sqlbuild_orchestration::warehouse_metadata::constants::RECORD_REMOVAL_CHUNK;
use sqlbuild_orchestration::warehouse_metadata::models::{
    WarehouseHistoryKind, WarehouseRecordHashRead, WarehouseRecordRemoval, WarehouseScanTokenRead,
    WarehouseScanTokenSave, WarehouseScanTokenState,
};

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::location_warning;
use crate::native_commands::models::{LocationMetadataSync, ScanToken};
use dagnet_commands::argv::models::Stream;
use dagnet_commands::location::main::refuse_rejected_sign_in::refuse_rejected_sign_in;

/// What a location says when its server doesn't know a reconcile request.
pub(crate) const OLDER_SERVER: &str = "the control server is older than this location and can't reconcile warehouse history by record; upgrade the server before its locations";

/// Whether a reconciling read of the current scan compares record hashes: a state table, not the catalog or statistics.
pub(crate) fn hash_reconciled(state: &LocationMetadataSync) -> bool {
    state.reconcile
        && !matches!(
            state.kind(),
            WarehouseHistoryKind::Catalog | WarehouseHistoryKind::Statistics
        )
}

/// Whether the server answered that it has no such request, as a server older than the location does.
pub(crate) fn older_server(error: &ClientError) -> bool {
    let status = match error {
        ClientError::Rejected(status) | ClientError::Refused { status, .. } => *status,
        _ => return false,
    };
    matches!(status.as_u16(), 404 | 405)
}

/// Load the change tokens the server keeps for this location's state tables, once after the location starts, and say whether the sync carries on; a server that can't answer leaves the map empty, so every table is read in full, and a server older than the location halts the sync. `Err` is a rejected sign-in.
pub(crate) async fn load_scan_tokens(
    mut state: LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    target: &str,
) -> (LocationMetadataSync, Result<bool, ClientError>) {
    if state.tokens_loaded {
        return (state, Ok(true));
    }
    let request = WarehouseScanTokenRead {
        session_id: poll.session_id,
        generation: state.generation,
    };
    let tokens = match client.scan_tokens(target, &request).await {
        Ok(tokens) => tokens.tokens,
        Err(error) if older_server(&error) => {
            return (halt_for_older_server(state, &error), Ok(false));
        }
        Err(error) if refuse_rejected_sign_in(&error).is_err() => return (state, Err(error)),
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!(
                    "Warehouse history change tokens unavailable ({error}); reading every state table in full this sync.\n"
                ),
            )]));
            state.tokens_loaded = true;
            return (state, Ok(true));
        }
    };
    let kinds = WarehouseHistoryKind::ALL.len();
    for token in tokens {
        let location = state
            .locations
            .iter()
            .position(|held| *held == token.location);
        let kind = WarehouseHistoryKind::ALL
            .iter()
            .position(|kind| *kind == token.kind);
        if let (Some(location), Some(kind)) = (location, kind) {
            state.change_tokens.insert(
                location * kinds + kind,
                ScanToken {
                    token: token.recorded.token,
                    reconciled: token.recorded.reconciled,
                    delivered: token.recorded.delivered,
                    mirrored: token.recorded.mirrored,
                },
            );
        }
    }
    state.tokens_loaded = true;
    (state, Ok(true))
}

/// Every record hash the mirror of the current scan's table holds, read before its first page is sent.
pub(crate) async fn load_held_hashes(
    state: &LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    target: &str,
) -> Result<HashSet<String>, ClientError> {
    let mut held: HashSet<String> = HashSet::new();
    let mut after: Option<String> = None;
    loop {
        let page = client
            .record_hashes(
                target,
                &WarehouseRecordHashRead {
                    session_id: poll.session_id,
                    generation: state.generation,
                    location: state.location().clone(),
                    kind: state.kind(),
                    after: after.take(),
                },
            )
            .await?;
        held.extend(page.hashes);
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    Ok(held)
}

/// After the last page of a reconciling read, remove the mirrored records the table no longer holds, and every mirrored row still without a hash, in requests of at most `RECORD_REMOVAL_CHUNK` hashes.
pub(crate) async fn remove_unseen(
    state: &LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    target: &str,
) -> Result<bool, ClientError> {
    let Some(held) = &state.held_hashes else {
        return Ok(false);
    };
    let mut gone: Vec<String> = held.difference(&state.seen_hashes).cloned().collect();
    gone.sort();
    let chunks: Vec<&[String]> = if gone.is_empty() {
        vec![&[]]
    } else {
        gone.chunks(RECORD_REMOVAL_CHUNK).collect()
    };
    let mut applied = false;
    for chunk in chunks {
        let removal = WarehouseRecordRemoval {
            session_id: poll.session_id,
            generation: state.generation,
            location: state.location().clone(),
            kind: state.kind(),
            hashes: chunk.to_vec(),
            scan_id: state.scan_id,
        };
        applied |= client.remove_records(target, &removal).await?.applied;
    }
    Ok(applied)
}

/// Keep the change token a completed scan recorded, or forget it, on the server; a server that can't take it costs only a full read after a restart.
pub(crate) async fn save_scan_token(
    state: &LocationMetadataSync,
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    (target, index): (&str, usize),
) -> Result<(), ControlError> {
    let kinds = WarehouseHistoryKind::ALL.len();
    let request = WarehouseScanTokenSave {
        session_id: poll.session_id,
        generation: state.generation,
        location: state.locations[index / kinds].clone(),
        kind: WarehouseHistoryKind::ALL[index % kinds],
        recorded: state
            .change_tokens
            .get(&index)
            .map(|recorded| WarehouseScanTokenState {
                token: recorded.token.clone(),
                reconciled: recorded.reconciled,
                delivered: recorded.delivered,
                mirrored: recorded.mirrored,
            }),
    };
    if let Err(error) = client.save_scan_token(target, &request).await {
        refuse_rejected_sign_in(&error)?;
        drop(write_output(&[(
            Stream::Stderr,
            &format!(
                "Warehouse history change token not kept ({error}); a restarted location reads this table in full once.\n"
            ),
        )]));
    }
    Ok(())
}

/// Stop the sync because the server is older than this location, dropping any page waiting for delivery so the next sync starts from its first table; it rests until the next run, request or publish.
pub(crate) fn halt_for_older_server(
    mut state: LocationMetadataSync,
    error: &ClientError,
) -> LocationMetadataSync {
    location_warning("warehouse sync stopped", format!("{OLDER_SERVER}: {error}"));
    drop(write_output(&[(
        Stream::Stderr,
        &format!("Warehouse history sync stopped: {OLDER_SERVER}: {error}.\n"),
    )]));
    state.pending = None;
    state.halt();
    state
}
