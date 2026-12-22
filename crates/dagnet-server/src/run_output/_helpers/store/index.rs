//! The control store's index of a run's output: chunks, segments, stream totals and what a cap dropped.

use std::collections::BTreeMap;

use chrono::SecondsFormat;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::run_output::constants::{HEAD_PART, MARKED_LINES, MARKS_PER_STATEMENT, TAIL_PART};
use crate::run_output::models::{
    PreparedChunk, PreparedSegment, StoredStream, StoredTotals, TailChunk,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// The segment rows `record_chunk` writes, with their PostgreSQL types.
const SEGMENT_COLUMNS: &[(&str, &str)] = &[
    ("node_key", "TEXT"),
    ("stream", "TEXT"),
    ("run_line", "BIGINT"),
    ("node_line", "BIGINT"),
    ("line_count", "BIGINT"),
    ("text_offset", "BIGINT"),
    ("text_bytes", "BIGINT"),
    ("read_at", "TIMESTAMPTZ"),
];
/// The mark rows `record_chunk` writes, with their PostgreSQL types.
const MARK_COLUMNS: &[(&str, &str)] = &[
    ("node_key", "TEXT"),
    ("node_line", "BIGINT"),
    ("stream", "TEXT"),
    ("level", "TEXT"),
    ("text", "TEXT"),
];
/// The stream totals `record_chunk` adds, with their PostgreSQL types.
const STREAM_COLUMNS: &[(&str, &str)] = &[
    ("node_key", "TEXT"),
    ("stream", "TEXT"),
    ("line_count", "BIGINT"),
    ("text_bytes", "BIGINT"),
    ("mark_count", "BIGINT"),
];

/// A fresh batch's starting position, or none for a retry. Check the claim even on retries.
pub(crate) async fn batch_position(
    transaction: ControlTransaction,
    (run_id, claim_id): (Uuid, Uuid),
    (batch, segments): (u64, &[PreparedSegment]),
) -> Result<(ControlTransaction, Option<StoredTotals>), ControlError> {
    let nodes: Vec<&str> = segments
        .iter()
        .map(|segment| segment.node_key.as_str())
        .collect();
    let listed = if transaction.is_postgres() {
        "SELECT jsonb_array_elements_text(CAST($4 AS JSONB))"
    } else {
        "SELECT value FROM json_each($4)"
    };
    let (transaction, rows) = query(transaction, &format!(
        "SELECT c.chunk, COALESCE(o.next_chunk,0) AS next_chunk, COALESCE(o.line_count,0) AS line_count, \
         COALESCE(o.head_bytes,0) AS head_bytes, COALESCE(o.tail_bytes,0) AS tail_bytes, \
         t.node_key, t.stream, t.line_count AS stream_lines, t.mark_count \
         FROM {{prefix}}runs r JOIN {{prefix}}snapshots s ON s.snapshot_id=r.snapshot_id \
         LEFT JOIN {{prefix}}run_output o ON o.run_id=r.run_id \
         LEFT JOIN {{prefix}}run_output_chunks c ON c.run_id=r.run_id AND c.claim_id=$2 AND c.batch=$3 \
         LEFT JOIN {{prefix}}run_output_streams t ON t.run_id=r.run_id AND t.node_key IN ({listed}) \
         WHERE r.run_id=$1 AND r.worker_instance=$2"),
        vec![
            Parameter::Id(run_id),
            Parameter::Id(claim_id),
            Parameter::Integer(integer(batch)?), Parameter::Json(json!(nodes)),
        ],
    )
    .await?;
    let row = rows.first().ok_or_else(|| {
        ControlError::Invalid("publication does not belong to an active run claim".into())
    })?;
    if !row["chunk"].is_null() {
        return Ok((transaction, None));
    }
    let mut totals: StoredTotals = decode_row(row.clone())?;
    totals.streams = rows
        .into_iter()
        .filter(|row| !row["node_key"].is_null())
        .map(decode_row)
        .collect::<Result<_, _>>()?;
    Ok((transaction, Some(totals)))
}

/// Index one chunk, numbering each segment's lines after the run's last and after its node's last; past `half` of a capped run's bytes the oldest later chunks go, and their object keys come back for deletion.
pub(crate) async fn record_chunk<P: crate::run_output::types::OutputProgress>(
    mut transaction: ControlTransaction,
    (chunk, totals): (&PreparedChunk, StoredTotals),
    half: Option<i64>,
) -> Result<(ControlTransaction, Vec<String>), ControlError> {
    let StoredTotals {
        next_chunk: number,
        line_count: run_lines,
        head_bytes: head,
        tail_bytes: tail,
        streams: stored,
    } = totals;
    let received_at = transaction.now;
    let part: &str = match half {
        Some(half) if tail > 0 || head + chunk.text_bytes > half => TAIL_PART,
        _ => HEAD_PART,
    };
    let lines = chunk
        .segments
        .iter()
        .map(|segment| segment.line_count)
        .sum::<i64>();
    let totals_sql = "INSERT INTO {prefix}run_output (run_id, next_chunk, line_count, head_bytes, tail_bytes, stored_bytes, omitted_bytes, omitted_lines, dropped_bytes) \
         VALUES ($1,1,$6,$2,$3,$4,0,0,$5) ON CONFLICT (run_id) DO UPDATE SET next_chunk={prefix}run_output.next_chunk+1, \
         head_bytes={prefix}run_output.head_bytes+$2, tail_bytes={prefix}run_output.tail_bytes+$3, stored_bytes={prefix}run_output.stored_bytes+$4, \
         dropped_bytes={prefix}run_output.dropped_bytes+$5, line_count={prefix}run_output.line_count+$6";
    let mut parameters = vec![
        Parameter::Id(chunk.run_id),
        Parameter::Integer(if part == HEAD_PART {
            chunk.text_bytes
        } else {
            0
        }),
        Parameter::Integer(if part == TAIL_PART {
            chunk.text_bytes
        } else {
            0
        }),
        Parameter::Integer(chunk.stored_bytes),
        Parameter::Integer(chunk.dropped_bytes),
        Parameter::Integer(lines),
    ];
    let insert = "INSERT INTO {prefix}run_output_chunks (run_id, chunk, claim_id, batch, object_key, text_bytes, received_at, part)";
    let postgres = transaction.is_postgres();
    let sql = if postgres {
        format!(
            "WITH totals AS ({totals_sql}), indexed AS ({insert} VALUES ($1,$7,$8,$9,$10,$11,$12,$13))"
        )
    } else {
        (transaction, _) = query(transaction, totals_sql, parameters).await?;
        parameters = vec![Parameter::Id(chunk.run_id)];
        format!("{insert} VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
    };
    parameters.extend([
        Parameter::Integer(number),
        Parameter::Id(chunk.claim_id),
        Parameter::Integer(integer(chunk.batch)?),
        Parameter::Text(chunk.object_key.clone()),
        Parameter::Integer(chunk.text_bytes),
        Parameter::Time(received_at),
        Parameter::Text(part.into()),
    ]);
    let run_id = chunk.run_id;
    let (segment_rows, stream_rows, mark_rows) = numbered(&chunk.segments, stored, run_lines + 1);
    let segment_table = transaction.json_rows(if postgres { "$14" } else { "$3" }, SEGMENT_COLUMNS);
    let stream_table = transaction.json_rows(if postgres { "$15" } else { "$2" }, STREAM_COLUMNS);
    let number_parameter = if postgres { "$7" } else { "$2" };
    let segments = format!(
        "INSERT INTO {{prefix}}run_output_segments (run_id, chunk, node_key, stream, run_line, node_line, line_count, text_offset, text_bytes, read_at) \
         SELECT $1, {number_parameter}, j.node_key, j.stream, j.run_line, j.node_line, j.line_count, j.text_offset, j.text_bytes, j.read_at FROM {segment_table}"
    );
    let streams = format!(
        "INSERT INTO {{prefix}}run_output_streams (run_id, node_key, stream, line_count, text_bytes, mark_count) \
         SELECT $1, j.node_key, j.stream, j.line_count, j.text_bytes, j.mark_count FROM {stream_table} WHERE true \
         ON CONFLICT (run_id, node_key, stream) DO UPDATE SET \
         line_count={{prefix}}run_output_streams.line_count+excluded.line_count, text_bytes={{prefix}}run_output_streams.text_bytes+excluded.text_bytes, \
         mark_count={{prefix}}run_output_streams.mark_count+excluded.mark_count"
    );
    let segment_data = Parameter::Json(Value::Array(segment_rows));
    let stream_data = Parameter::Json(Value::Array(stream_rows));
    if postgres {
        parameters.extend([segment_data, stream_data]);
        (transaction, _) = query(
            transaction,
            &format!(
                "{sql}, segments AS ({segments}), streams AS ({streams}) {}",
                P::NOTIFICATIONS
            ),
            parameters,
        )
        .await?;
    } else {
        (transaction, _) = query(transaction, &sql, parameters).await?;
        if !chunk.segments.is_empty() {
            (transaction, _) = query(
                transaction,
                &segments,
                vec![
                    Parameter::Id(run_id),
                    Parameter::Integer(number),
                    segment_data,
                ],
            )
            .await?;
            (transaction, _) = query(
                transaction,
                &streams,
                vec![Parameter::Id(run_id), stream_data],
            )
            .await?;
        }
    }
    let mark_table = transaction.json_rows("$2", MARK_COLUMNS);
    for slice in mark_rows.chunks(MARKS_PER_STATEMENT) {
        (transaction, _) = query(transaction, &format!(
            "INSERT INTO {{prefix}}run_output_marks (run_id, node_key, node_line, stream, level, text) \
             SELECT $1, j.node_key, j.node_line, j.stream, j.level, j.text FROM {mark_table}"),
            vec![Parameter::Id(run_id), Parameter::Json(Value::Array(slice.to_vec()))]).await?;
    }
    if !postgres {
        transaction.changes.insert(P::progress(chunk.run_id));
    }
    match half {
        Some(half) if part == TAIL_PART => {
            drop_oldest_tail(transaction, (chunk.run_id, number), half).await
        }
        _ => Ok((transaction, Vec::new())),
    }
}

/// Number each segment after the run's last line and its node's last line, keeping each stream's first marks.
fn numbered(
    segments: &[PreparedSegment],
    stored: Vec<StoredStream>,
    mut run_line: i64,
) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let mut node_lines: BTreeMap<String, i64> = BTreeMap::new();
    let mut streams: BTreeMap<(String, String), (i64, i64, i64)> = BTreeMap::new();
    let mut stream_marks: BTreeMap<(String, String), i64> = BTreeMap::new();
    for row in stored {
        *node_lines.entry(row.node_key.clone()).or_default() += row.line_count;
        stream_marks.insert((row.node_key, row.stream), row.mark_count);
    }
    let mut segment_rows: Vec<Value> = Vec::with_capacity(segments.len());
    let mut mark_rows: Vec<Value> = Vec::new();
    for segment in segments {
        let stream: &str = segment.stream.as_str();
        let key = (segment.node_key.clone(), stream.to_owned());
        let lines = node_lines.entry(segment.node_key.clone()).or_default();
        let node_line: i64 = *lines + 1;
        let marked = stream_marks.entry(key.clone()).or_default();
        let room: usize =
            MARKED_LINES.saturating_sub(usize::try_from(*marked).unwrap_or(MARKED_LINES));
        let marks = &segment.marks[..segment.marks.len().min(room)];
        let kept: i64 = i64::try_from(marks.len()).unwrap_or(i64::MAX);
        segment_rows.push(json!({
            "node_key": segment.node_key, "stream": stream, "run_line": run_line, "node_line": node_line,
            "line_count": segment.line_count, "text_offset": segment.text_offset,
            "text_bytes": segment.text_bytes,
            "read_at": segment.read_at.to_rfc3339_opts(SecondsFormat::Micros, true),
        }));
        mark_rows.extend(marks.iter().map(|(offset, level, text)| {
            json!({"node_key": segment.node_key, "node_line": node_line + offset,
                    "stream": stream, "level": level.as_str(), "text": text})
        }));
        let total = streams.entry(key).or_default();
        *total = (
            total.0 + segment.line_count,
            total.1 + segment.text_bytes,
            total.2 + kept,
        );
        *lines += segment.line_count;
        *marked += kept;
        run_line += segment.line_count;
    }
    let stream_rows: Vec<Value> = streams
        .into_iter()
        .map(
            |((node_key, stream), (line_count, text_bytes, mark_count))| {
                json!({"node_key": node_key, "stream": stream, "line_count": line_count,
                "text_bytes": text_bytes, "mark_count": mark_count})
            },
        )
        .collect();
    (segment_rows, stream_rows, mark_rows)
}

/// Drop the oldest later chunks, never the newest, until the run's last part fits in `half`.
async fn drop_oldest_tail(
    mut transaction: ControlTransaction,
    (run_id, newest): (Uuid, i64),
    half: i64,
) -> Result<(ControlTransaction, Vec<String>), ControlError> {
    let mut dropped: Vec<String> = Vec::new();
    loop {
        let rows: Vec<TailChunk>;
        (transaction, rows) = query_records(transaction,
            "SELECT c.chunk, c.text_bytes, c.object_key, CAST(COALESCE((SELECT SUM(s.line_count) FROM {prefix}run_output_segments s \
             WHERE s.run_id=c.run_id AND s.chunk=c.chunk), 0) AS BIGINT) AS lines FROM {prefix}run_output_chunks c JOIN {prefix}run_output o ON o.run_id=c.run_id \
             WHERE c.run_id=$1 AND c.part='tail' AND c.chunk<$2 AND o.tail_bytes>$3 ORDER BY c.chunk LIMIT 1",
            vec![Parameter::Id(run_id), Parameter::Integer(newest), Parameter::Integer(half)]).await?;
        let Some(TailChunk {
            chunk,
            text_bytes: bytes,
            object_key: key,
            lines,
        }) = rows.into_iter().next()
        else {
            return Ok((transaction, dropped));
        };
        for sql in [
            "DELETE FROM {prefix}run_output_marks WHERE run_id=$1 AND EXISTS (SELECT 1 FROM {prefix}run_output_segments s \
             WHERE s.run_id=$1 AND s.chunk=$2 AND s.node_key={prefix}run_output_marks.node_key \
             AND {prefix}run_output_marks.node_line>=s.node_line AND {prefix}run_output_marks.node_line<s.node_line+s.line_count)",
            "DELETE FROM {prefix}run_output_segments WHERE run_id=$1 AND chunk=$2",
            "DELETE FROM {prefix}run_output_chunks WHERE run_id=$1 AND chunk=$2",
        ] {
            (transaction, _) = query(
                transaction,
                sql,
                vec![Parameter::Id(run_id), Parameter::Integer(chunk)],
            )
            .await?;
        }
        (transaction, _) = query(transaction,
            "UPDATE {prefix}run_output SET tail_bytes=tail_bytes-$2, omitted_bytes=omitted_bytes+$2, omitted_lines=omitted_lines+$3 WHERE run_id=$1",
            vec![Parameter::Id(run_id), Parameter::Integer(bytes), Parameter::Integer(lines)]).await?;
        dropped.push(key);
    }
}

fn integer(value: u64) -> Result<i64, ControlError> {
    i64::try_from(value)
        .map_err(|_| ControlError::Invalid("run output counter is out of range".into()))
}
