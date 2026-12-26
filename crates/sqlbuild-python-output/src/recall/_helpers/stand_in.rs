//! An invocation whose worker never recorded its header or its delivery rows: copied with stand-ins once no more of its rows can come.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use dagnet_server::runs::models::RecallDeliveryInvocation;
use sqlbuild_orchestration::run_output::models::RecallRecord;
use sqlbuild_recall::records::constants::ORCHESTRATED_ORIGIN;
use sqlbuild_recall::records::main::delivery_row::delivery_row;
use sqlbuild_recall::records::main::invocation_row::invocation_row;
use sqlbuild_recall::records::main::parse_timestamp::parse_timestamp;
use sqlbuild_recall::records::models::{
    DeliveryCounts, InvocationContext, RecallRow, RecallValue, RowEnvelope,
};
use sqlbuild_recall::schema::models::Table;
use sqlbuild_recall::writer::constants::{
    DEFAULT_HEARTBEAT_INTERVAL_MS, HEARTBEAT_STALE_INTERVALS,
};
use sqlbuild_recall::writer::models::DeliveryStream;

/// What an invocation's copied pages showed of its header: whether one came, whether its delivery rows came, its earliest heartbeat, preferring one that names the command, and the latest time a heartbeat declared it abandoned.
#[derive(Default)]
pub(crate) struct HeaderWatch {
    header: bool,
    delivery: bool,
    first_beat: Option<BTreeMap<String, RecallValue>>,
    stale_at: Option<DateTime<Utc>>,
}

/// The header a copied invocation ends with.
#[derive(Debug, PartialEq)]
pub(crate) enum Header {
    /// Its own.
    Own,
    /// One from its first heartbeat, marked `history_incomplete`.
    StandIn(RecallRow),
    /// None yet, while its rows may still come; a later pass copies it again.
    Waiting,
}

/// `watch` with one page's records seen.
pub(crate) fn watched(mut watch: HeaderWatch, records: &[RecallRecord]) -> HeaderWatch {
    for record in records {
        match record.table {
            Table::Invocations => watch.header = true,
            Table::Delivery => watch.delivery = true,
            Table::Heartbeats => {
                watch.stale_at = watch.stale_at.max(timestamp(&record.values, "stale_at"));
                if earlier_beat(&record.values, watch.first_beat.as_ref()) {
                    watch.first_beat = Some(record.values.clone());
                }
            }
            _ => {}
        }
    }
    watch
}

/// The header to write for a copied invocation that has none, once no more of its rows can come: its run ended and its last heartbeat went stale, or without heartbeats, the default stale window passed since its run ended. It names the command, subcommand, host and 32-bit process ID its first heartbeat recorded.
pub(crate) fn stand_in(
    watch: &HeaderWatch,
    (invocation, producer_version): (&RecallDeliveryInvocation, &str),
    now: DateTime<Utc>,
) -> Header {
    if watch.header {
        return Header::Own;
    }
    if !settled(watch, invocation, now) {
        return Header::Waiting;
    }
    let beat: BTreeMap<String, RecallValue> = watch.first_beat.clone().unwrap_or_default();
    let envelope = RowEnvelope {
        invocation_id: invocation.invocation_id.clone(),
        invocation_started_at: invocation.invocation_started_at.clone(),
        producer_version: producer_version.to_owned(),
    };
    let context = InvocationContext {
        command: text(&beat, "command").map(str::to_owned),
        subcommand: text(&beat, "subcommand").map(str::to_owned),
        host_token: text(&beat, "host_token").map(str::to_owned),
        pid: match beat.get("pid") {
            Some(&RecallValue::Integer(pid @ 0..=0xFFFF_FFFF)) => Some(pid as u32),
            _ => None,
        },
        origin: Some(ORCHESTRATED_ORIGIN.to_owned()),
        history_incomplete: true,
        ..InvocationContext::default()
    };
    Header::StandIn(invocation_row(&envelope, &context))
}

/// Whether no more of the invocation's rows can come: its run ended and its last heartbeat went stale, or without heartbeats, the default stale window passed since its run ended.
pub(crate) fn settled(
    watch: &HeaderWatch,
    invocation: &RecallDeliveryInvocation,
    now: DateTime<Utc>,
) -> bool {
    let window = Duration::from_millis(DEFAULT_HEARTBEAT_INTERVAL_MS) * HEARTBEAT_STALE_INTERVALS;
    let settles_at: DateTime<Utc> = match watch.stale_at {
        Some(stale_at) => stale_at.max(invocation.run_ended_at),
        None => invocation.run_ended_at + window,
    };
    now >= settles_at
}

/// A delivery row for each stream, its flush incomplete, for a copied invocation whose worker wrote none; `None` when its own came. With the header, its invocation-stream row marks the invocation delivered, so a store holding these is not copied again, and readers see its history as incomplete.
pub(crate) fn delivery_stand_in(
    watch: &HeaderWatch,
    (invocation, producer_version): (&RecallDeliveryInvocation, &str),
    written_at: &str,
) -> Option<Vec<RecallRow>> {
    if watch.delivery {
        return None;
    }
    let envelope = RowEnvelope {
        invocation_id: invocation.invocation_id.clone(),
        invocation_started_at: invocation.invocation_started_at.clone(),
        producer_version: producer_version.to_owned(),
    };
    Some(
        DeliveryStream::ALL
            .iter()
            .map(|stream| {
                delivery_row(
                    &envelope,
                    stream.as_str(),
                    (&DeliveryCounts::default(), false),
                    written_at,
                )
            })
            .collect(),
    )
}

/// Whether the heartbeat `values` comes before `first`: one naming the command first, then the earlier beat.
fn earlier_beat(
    values: &BTreeMap<String, RecallValue>,
    first: Option<&BTreeMap<String, RecallValue>>,
) -> bool {
    let key = |beat: &BTreeMap<String, RecallValue>| {
        (text(beat, "command").is_none(), timestamp(beat, "beat_at"))
    };
    first.is_none_or(|first| key(values) < key(first))
}

/// The text column `name` of `values`, when set.
fn text<'a>(values: &'a BTreeMap<String, RecallValue>, name: &str) -> Option<&'a str> {
    match values.get(name) {
        Some(RecallValue::Text(value)) => Some(value),
        _ => None,
    }
}

/// The timestamp column `name` of `values`, when it parses.
fn timestamp(values: &BTreeMap<String, RecallValue>, name: &str) -> Option<DateTime<Utc>> {
    parse_timestamp(text(values, name)?).map(DateTime::<Utc>::from)
}
