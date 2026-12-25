use std::collections::BTreeMap;

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use sqlbuild_orchestration::run_core::runs::models::RecallDeliveryInvocation;
use sqlbuild_orchestration::run_output::models::RecallRecord;
use sqlbuild_recall::records::constants::ORCHESTRATED_ORIGIN;
use sqlbuild_recall::records::main::invocation_row::invocation_row;
use sqlbuild_recall::records::models::{InvocationContext, RecallRow, RecallValue, RowEnvelope};
use sqlbuild_recall::schema::models::Table;
use uuid::Uuid;

use crate::recall::_helpers::stand_in::{
    Header, HeaderWatch, delivery_stand_in, stand_in, watched,
};
use crate::recall::tests::test_types::StandInTestCase;

const INVOCATION_ID: &str = "worker/claim";
const INVOCATION_STARTED_AT: &str = "2026-01-01T23:59:00.000000Z";
const RUN_ENDED_AT: &str = "2026-01-02T00:00:00Z";
const PRODUCER_VERSION: &str = "test";
/// The process every test heartbeat records.
pub(crate) const PID: u32 = 4321;

/// The stand-in header naming the command and process its first heartbeat recorded.
pub(crate) fn stand_in_header((command, pid): (Option<&str>, Option<u32>)) -> Header {
    let envelope = RowEnvelope {
        invocation_id: INVOCATION_ID.to_owned(),
        invocation_started_at: INVOCATION_STARTED_AT.to_owned(),
        producer_version: PRODUCER_VERSION.to_owned(),
    };
    Header::StandIn(invocation_row(
        &envelope,
        &InvocationContext {
            command: command.map(str::to_owned),
            pid,
            origin: Some(ORCHESTRATED_ORIGIN.to_owned()),
            history_incomplete: true,
            ..InvocationContext::default()
        },
    ))
}

/// What `stand_in` decides for the test case's copied pages.
pub(crate) fn decided(test_case: &StandInTestCase) -> Header {
    let ended: DateTime<Utc> = DateTime::parse_from_rfc3339(RUN_ENDED_AT)
        .expect("a valid timestamp")
        .to_utc();
    let at = |seconds: i64| {
        RecallValue::Text(
            (ended + TimeDelta::seconds(seconds)).to_rfc3339_opts(SecondsFormat::Micros, true),
        )
    };
    let records: Vec<RecallRecord> = test_case
        .heartbeats
        .iter()
        .map(|(beat_at, stale_at, command)| RecallRecord {
            table: Table::Heartbeats,
            values: BTreeMap::from([
                ("beat_at".to_owned(), at(*beat_at)),
                ("stale_at".to_owned(), at(*stale_at)),
                (
                    "command".to_owned(),
                    command.map_or(RecallValue::Null, |command| {
                        RecallValue::Text(command.to_owned())
                    }),
                ),
                ("pid".to_owned(), RecallValue::Integer(i64::from(PID))),
            ]),
        })
        .chain(test_case.header.then(|| RecallRecord {
            table: Table::Invocations,
            values: BTreeMap::new(),
        }))
        .collect();
    stand_in(
        &watched(HeaderWatch::default(), &records),
        (&claimed(ended), PRODUCER_VERSION),
        ended + TimeDelta::seconds(test_case.decided_after),
    )
}

/// The claimed invocation every test copies, its run ended at `ended`.
fn claimed(ended: DateTime<Utc>) -> RecallDeliveryInvocation {
    RecallDeliveryInvocation {
        invocation_id: INVOCATION_ID.to_owned(),
        invocation_started_at: INVOCATION_STARTED_AT.to_owned(),
        run_id: Uuid::nil(),
        run_ended_at: ended,
    }
}

/// The `(stream, flush_complete)` of each stand-in delivery row for copied pages that did or did not hold the invocation's own delivery rows.
pub(crate) fn stand_in_deliveries(own_delivery: bool) -> Option<Vec<(RecallValue, RecallValue)>> {
    let records: Vec<RecallRecord> = own_delivery
        .then(|| RecallRecord {
            table: Table::Delivery,
            values: BTreeMap::new(),
        })
        .into_iter()
        .collect();
    let ended: DateTime<Utc> = DateTime::parse_from_rfc3339(RUN_ENDED_AT)
        .expect("a valid timestamp")
        .to_utc();
    let column =
        |row: &RecallRow, name: &str| row.value(name).cloned().unwrap_or(RecallValue::Null);
    delivery_stand_in(
        &watched(HeaderWatch::default(), &records),
        (&claimed(ended), PRODUCER_VERSION),
        RUN_ENDED_AT,
    )
    .map(|rows| {
        rows.iter()
            .map(|row| (column(row, "stream"), column(row, "flush_complete")))
            .collect()
    })
}
