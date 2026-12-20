//! A location's warehouse history sync, as a location runs it once it starts or restarts: it registers a new session, reads which build records the server mirrors, sends only those it lacks in full pages, and removes the ones its state table no longer holds.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::platform::main::work::connect_location_work::connect_location_work;
use crate::platform::models::{
    LocationHealth, LocationHealthReport, LocationWorkClient, WarehouseSyncProgress,
};
use crate::runs::tests::load_gate_test_types::LocationSynced;
use crate::warehouse_metadata::constants::{MAX_HISTORY_PAGE_RECORDS, RECORD_REMOVAL_CHUNK};
use crate::warehouse_metadata::main::reconcile::record_hash::page_record_hash;
use crate::warehouse_metadata::models::{
    MetadataBatch, MetadataScan, WarehouseHistoryKind, WarehouseRecordHashRead,
    WarehouseRecordRemoval, WarehouseScanTokenRead, WarehouseScanTokenSave,
    WarehouseScanTokenState, WarehouseStateLocation, WarehouseSyncDueRead,
};
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_store::store::models::ControlStore;

/// The target the load gate's location syncs.
const TARGET: &str = "development";

/// A client signed in as `location` with a location token `context` issues, as a location's process holds.
pub(crate) async fn location_client(
    store: &ControlStore,
    (api_url, context): (&str, &AuditContext),
    location: Uuid,
) -> LocationWorkClient {
    let token = issue_token(
        store,
        context,
        CredentialScope::Location {
            location_id: location,
        },
        Utc::now() + chrono::Duration::hours(1),
    )
    .await
    .expect("location token");
    connect_location_work((api_url, &token.bearer), location).expect("location client")
}

/// The build records the location's state table holds: `builds` builds of every node of `nodes`, the oldest `dropped` builds of every tenth node gone and `extra` newer builds of every fifth node added, so a restart's reconcile both sends and removes records.
pub(crate) fn build_history(
    nodes: &[String],
    builds: usize,
    (dropped, extra): (usize, usize),
) -> Vec<Value> {
    nodes
        .iter()
        .enumerate()
        .flat_map(|(index, node)| {
            let first = dropped * usize::from(index % 10 == 0);
            let last = builds + extra * usize::from(index % 5 == 0);
            (first..last).map(move |build| build_record(node, build))
        })
        .collect()
}

/// One build of `node`: its definition differs per build, as a model's SQL changes between builds.
fn build_record(node: &str, build: usize) -> Value {
    let definition = format!(
        "select order_id, customer_id, status, amount_{build} as amount, ordered_at\nfrom {{{{ ref('{node}_source') }}}}\nwhere ordered_at >= dateadd(day, -{build}, current_date)\n"
    );
    json!({
        "event_id": format!("{node}-build-{build}"),
        "state_database": null, "state_schema": "main",
        "node_type": "model", "node_name": node,
        "target_database": null, "target_schema": "main", "target_name": node,
        "run_id": format!("run-{build}"),
        "definition_hash": format!("{node}-definition-{build}"),
        "version_hash": format!("{node}-version-{build}"),
        "schema_fingerprint": "order_id,customer_id,status,amount,ordered_at",
        "definition": definition,
        "metadata_json": "{}",
        "ts": format!("2026-12-{:02}T{:02}:00:00Z", 1 + build % 28, build % 24),
    })
}

/// After `after`, run the location's sync of `records` as a location that just started: the time from its start to its last removal, and what it read, sent and removed; `Err` says which request failed.
pub(crate) async fn sync_after(
    client: LocationWorkClient,
    (generation, records): (i64, Vec<Value>),
    after: Duration,
) -> Result<LocationSynced, String> {
    tokio::time::sleep(after).await;
    let started = Instant::now();
    let synced = sync_history(&client, generation, &records).await?;
    Ok(LocationSynced {
        sync_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        ..synced
    })
}

/// The health a location reports after each delivered page of its build records: `sent` records so far in `elapsed`, and on the report that completes the sync, the records the server then mirrored.
fn sync_health(
    (session_id, generation): (Uuid, i64),
    (sent, elapsed): (u64, Duration),
    mirrored: Option<u64>,
) -> LocationHealthReport {
    let elapsed_millis = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    LocationHealthReport {
        event_id: Uuid::now_v7(),
        session_id,
        target: TARGET.into(),
        health: LocationHealth::WarehouseSync {
            generation,
            location: WarehouseStateLocation {
                database: None,
                schema: "main".into(),
            },
            table: WarehouseHistoryKind::Fingerprints,
            failure: None,
            records_sent: sent,
            elapsed_millis,
            error: None,
            read_failure: None,
            page_limit: None,
            progress: Some(WarehouseSyncProgress {
                position: 1,
                kinds: 1,
                rows: sent,
                elapsed_millis,
                completed: mirrored.is_some(),
                halted: false,
            }),
            next_sync_at: None,
            mirrored_records: mirrored,
            failing_since: None,
            retry_at: None,
            retry_seconds: None,
        },
    }
}

/// A location's sync of the build records in `records`, from registering its session to removing what the table no longer holds, reporting its health after each page as a location does.
pub(crate) async fn sync_history(
    client: &LocationWorkClient,
    generation: i64,
    records: &[Value],
) -> Result<LocationSynced, String> {
    let session_id = Uuid::now_v7();
    let began = Instant::now();
    let kind = WarehouseHistoryKind::Fingerprints;
    let location = WarehouseStateLocation {
        database: None,
        schema: "main".into(),
    };
    client
        .report_health(&LocationHealthReport {
            event_id: Uuid::now_v7(),
            session_id,
            target: TARGET.into(),
            health: LocationHealth::Heartbeat {},
        })
        .await
        .map_err(|error| format!("register the location's session: {error}"))?;
    client
        .metadata_sync_due(
            TARGET,
            &WarehouseSyncDueRead {
                session_id,
                generation,
            },
        )
        .await
        .map_err(|error| format!("ask whether a sync is due: {error}"))?;
    client
        .scan_tokens(
            TARGET,
            &WarehouseScanTokenRead {
                session_id,
                generation,
            },
        )
        .await
        .map_err(|error| format!("load the change tokens: {error}"))?;
    let mut held: HashSet<String> = HashSet::new();
    let mut after: Option<String> = None;
    for _ in 0_u64.. {
        let page = client
            .record_hashes(
                TARGET,
                &WarehouseRecordHashRead {
                    session_id,
                    generation,
                    location: location.clone(),
                    kind,
                    after: after.take(),
                },
            )
            .await
            .map_err(|error| format!("read the mirrored record hashes: {error}"))?;
        held.extend(page.hashes);
        let Some(next) = page.next else {
            break;
        };
        after = Some(next);
    }
    let scan_id = Uuid::now_v7();
    let pages: Vec<&[Value]> = records.chunks(MAX_HISTORY_PAGE_RECORDS).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut sent = 0_u64;
    let mut mirrored: Option<u64> = None;
    for (index, page) in pages.iter().enumerate() {
        let missing: Vec<Value> = page
            .iter()
            .filter(|record| {
                let hash = page_record_hash(kind, record).expect("a build record hashes");
                let missing = !held.contains(&hash);
                seen.insert(hash);
                missing
            })
            .cloned()
            .collect();
        sent += missing.len() as u64;
        mirrored = client
            .sync_metadata(
                TARGET,
                &MetadataBatch {
                    kind,
                    session_id,
                    generation,
                    records: missing,
                    scan: Some(MetadataScan {
                        scan_id,
                        location: location.clone(),
                        complete: false,
                        skipped_relations: Vec::new(),
                    }),
                    last_page: index + 1 == pages.len(),
                },
            )
            .await
            .map_err(|error| format!("send history page {index}: {error}"))?
            .mirrored_records
            .or(mirrored);
        client
            .report_health(&sync_health(
                (session_id, generation),
                (sent, began.elapsed()),
                None,
            ))
            .await
            .map_err(|error| format!("report the sync's health after page {index}: {error}"))?;
    }
    let mut gone: Vec<String> = held.difference(&seen).cloned().collect();
    gone.sort();
    let removed = gone.len() as u64;
    // A removal with no hashes still goes, so the server removes rows the read would have sent.
    let none: &[String] = &[];
    let chunks = std::iter::once(none)
        .filter(|_| gone.is_empty())
        .chain(gone.chunks(RECORD_REMOVAL_CHUNK));
    for chunk in chunks {
        client
            .remove_records(
                TARGET,
                &WarehouseRecordRemoval {
                    session_id,
                    generation,
                    location: location.clone(),
                    kind,
                    hashes: chunk.to_vec(),
                    scan_id,
                },
            )
            .await
            .map_err(|error| format!("remove records the table no longer holds: {error}"))?;
    }
    client
        .report_health(&sync_health(
            (session_id, generation),
            (sent, began.elapsed()),
            Some(mirrored.unwrap_or_default()),
        ))
        .await
        .map_err(|error| format!("report the completed sync's health: {error}"))?;
    client
        .save_scan_token(
            TARGET,
            &WarehouseScanTokenSave {
                session_id,
                generation,
                location: location.clone(),
                kind,
                recorded: Some(WarehouseScanTokenState {
                    token: format!("build-history-{scan_id}"),
                    reconciled: true,
                    delivered: true,
                    mirrored,
                }),
            },
        )
        .await
        .map_err(|error| format!("save the scan's change token: {error}"))?;
    Ok(LocationSynced {
        held: held.len() as u64,
        sent,
        removed,
        sync_ms: 0,
    })
}
