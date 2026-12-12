//! The control store's index of a run's output: chunks, segments, stream totals and what a cap dropped.

use std::collections::BTreeMap;

use chrono::SecondsFormat;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::run_output::constants::{HEAD_PART, MARKED_LINES, MARKS_PER_STATEMENT, TAIL_PART};
use crate::run_output::models::{
    OutputLevel, PreparedChunk, PreparedSegment, StoredStream, StoredTotals, TailChunk,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::query_records::query_records;
use crate::store::models::{Change, ControlTransaction, Parameter};

/// The segment rows `record_segments` writes, with their PostgreSQL types.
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
/// The mark rows `record_segments` writes, with their PostgreSQL types.
const MARK_COLUMNS: &[(&str, &str)] = &[
    ("node_key", "TEXT"),
    ("node_line", "BIGINT"),
    ("stream", "TEXT"),
    ("level", "TEXT"),
    ("text", "TEXT"),
];
/// The stream totals `record_segments` adds, with their PostgreSQL types.
const STREAM_COLUMNS: &[(&str, &str)] = &[
    ("node_key", "TEXT"),
    ("stream", "TEXT"),
    ("line_count", "BIGINT"),
    ("text_bytes", "BIGINT"),
    ("mark_count", "BIGINT"),
];

/// Whether this claim already stored `batch`.
pub(crate) async fn batch_stored(
    transaction: ControlTransaction,
    (run_id, claim_id): (Uuid, Uuid),
    batch: u64,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT chunk FROM sqb_run_output_chunks WHERE run_id=$1 AND claim_id=$2 AND batch=$3",
        vec![
            Parameter::Id(run_id),
            Parameter::Id(claim_id),
            Parameter::Integer(integer(batch)?),
        ],
    )
    .await?;
    Ok((transaction, !rows.is_empty()))
}

/// Index one chunk, numbering each segment's lines after the run's last and after its node's last; past `half` of a capped run's bytes the oldest later chunks go, and their object keys come back for deletion.
pub(crate) async fn record_chunk(
    transaction: ControlTransaction,
    chunk: &PreparedChunk,
    half: Option<i64>,
) -> Result<(ControlTransaction, Vec<String>), ControlError> {
    let (mut transaction, totals) = totals(transaction, chunk.run_id).await?;
    let StoredTotals {
        next_chunk: number,
        line_count: mut run_lines,
        head_bytes: head,
        tail_bytes: tail,
    } = totals;
    let received_at = transaction.now;
    let part: &str = match half {
        Some(half) if tail > 0 || head + chunk.text_bytes > half => TAIL_PART,
        _ => HEAD_PART,
    };
    (transaction, _) = query(transaction,
        "INSERT INTO sqb_run_output_chunks (run_id, chunk, claim_id, batch, object_key, text_bytes, received_at, part) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        vec![Parameter::Id(chunk.run_id), Parameter::Integer(number), Parameter::Id(chunk.claim_id),
            Parameter::Integer(integer(chunk.batch)?), Parameter::Text(chunk.object_key.clone()),
            Parameter::Integer(chunk.text_bytes), Parameter::Time(received_at), Parameter::Text(part.into())]).await?;
    (transaction, _) = query(transaction,
        "UPDATE sqb_run_output SET next_chunk=next_chunk+1, head_bytes=head_bytes+$2, tail_bytes=tail_bytes+$3, \
         stored_bytes=stored_bytes+$4, dropped_bytes=dropped_bytes+$5 WHERE run_id=$1",
        vec![Parameter::Id(chunk.run_id),
            Parameter::Integer(if part == HEAD_PART { chunk.text_bytes } else { 0 }),
            Parameter::Integer(if part == TAIL_PART { chunk.text_bytes } else { 0 }),
            Parameter::Integer(chunk.stored_bytes), Parameter::Integer(chunk.dropped_bytes)]).await?;
    transaction = record_segments(
        transaction,
        (chunk.run_id, number, run_lines + 1),
        &chunk.segments,
    )
    .await?;
    run_lines += chunk
        .segments
        .iter()
        .map(|segment| segment.line_count)
        .sum::<i64>();
    (transaction, _) = query(
        transaction,
        "UPDATE sqb_run_output SET line_count=$2 WHERE run_id=$1",
        vec![Parameter::Id(chunk.run_id), Parameter::Integer(run_lines)],
    )
    .await?;
    transaction
        .changes
        .insert(Change::RunProgress(chunk.run_id));
    match half {
        Some(half) if part == TAIL_PART => {
            drop_oldest_tail(transaction, (chunk.run_id, number), half).await
        }
        _ => Ok((transaction, Vec::new())),
    }
}

/// Start the run's totals once, and read them.
async fn totals(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, StoredTotals), ControlError> {
    let (transaction, _) = query(transaction,
        "INSERT INTO sqb_run_output (run_id, next_chunk, line_count, head_bytes, tail_bytes, stored_bytes, omitted_bytes, omitted_lines, dropped_bytes) \
         VALUES ($1,0,0,0,0,0,0,0,0) ON CONFLICT (run_id) DO NOTHING",
        vec![Parameter::Id(run_id)]).await?;
    let (transaction, rows): (ControlTransaction, Vec<StoredTotals>) = query_records(
        transaction,
        "SELECT next_chunk, line_count, head_bytes, tail_bytes FROM sqb_run_output WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let found: StoredTotals = rows
        .into_iter()
        .next()
        .ok_or_else(|| ControlError::Invalid("run output totals are missing".into()))?;
    Ok((transaction, found))
}

/// Index `segments` in statements that do not grow with their number: each numbered after the run's last line from `run_line` and after its node's last line, keeping each stream's first `MARKED_LINES` marks, and the totals of each node's streams.
async fn record_segments(
    transaction: ControlTransaction,
    (run_id, chunk, mut run_line): (Uuid, i64, i64),
    segments: &[PreparedSegment],
) -> Result<ControlTransaction, ControlError> {
    if segments.is_empty() {
        return Ok(transaction);
    }
    let postgres = transaction.is_postgres();
    let nodes: Vec<&str> = segments
        .iter()
        .map(|segment| segment.node_key.as_str())
        .collect();
    let listed = if postgres {
        "SELECT jsonb_array_elements_text(CAST($2 AS JSONB))"
    } else {
        "SELECT value FROM json_each($2)"
    };
    let (transaction, stored): (ControlTransaction, Vec<StoredStream>) = query_records(
        transaction,
        &format!(
            "SELECT node_key, stream, line_count, mark_count FROM sqb_run_output_streams \
             WHERE run_id=$1 AND node_key IN ({listed})"
        ),
        vec![Parameter::Id(run_id), Parameter::Json(json!(nodes))],
    )
    .await?;
    let mut node_lines: BTreeMap<String, i64> = BTreeMap::new();
    let mut streams: BTreeMap<(String, String), (i64, i64, i64)> = BTreeMap::new();
    let mut stream_marks: BTreeMap<(String, String), i64> = BTreeMap::new();
    for row in stored {
        *node_lines.entry(row.node_key.clone()).or_default() += row.line_count;
        stream_marks.insert((row.node_key, row.stream), row.mark_count);
    }
    let mut segment_rows: Vec<Value> = Vec::with_capacity(segments.len());
    let mut mark_rows: Vec<(&PreparedSegment, i64, &(i64, OutputLevel, String))> = Vec::new();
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
        mark_rows.extend(marks.iter().map(|mark| (segment, node_line, mark)));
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
    let (transaction, _) = query(transaction, &format!(
        "INSERT INTO sqb_run_output_segments (run_id, chunk, node_key, stream, run_line, node_line, line_count, text_offset, text_bytes, read_at) \
         SELECT $1, $2, j.node_key, j.stream, j.run_line, j.node_line, j.line_count, j.text_offset, j.text_bytes, j.read_at FROM {}",
        json_rows(postgres, 3, SEGMENT_COLUMNS)),
        vec![Parameter::Id(run_id), Parameter::Integer(chunk), Parameter::Json(Value::Array(segment_rows))]).await?;
    let mut transaction = transaction;
    for slice in mark_rows.chunks(MARKS_PER_STATEMENT) {
        let rows: Vec<Value> = slice
            .iter()
            .map(|(segment, node_line, (offset, level, text))| {
                json!({"node_key": segment.node_key, "node_line": node_line + offset,
                    "stream": segment.stream.as_str(), "level": level.as_str(), "text": text})
            })
            .collect();
        (transaction, _) = query(transaction, &format!(
            "INSERT INTO sqb_run_output_marks (run_id, node_key, node_line, stream, level, text) \
             SELECT $1, j.node_key, j.node_line, j.stream, j.level, j.text FROM {}",
            json_rows(postgres, 2, MARK_COLUMNS)),
            vec![Parameter::Id(run_id), Parameter::Json(Value::Array(rows))]).await?;
    }
    let (transaction, _) = query(transaction, &format!(
        "INSERT INTO sqb_run_output_streams (run_id, node_key, stream, line_count, text_bytes, mark_count) \
         SELECT $1, j.node_key, j.stream, j.line_count, j.text_bytes, j.mark_count FROM {} \
         ON CONFLICT (run_id, node_key, stream) DO UPDATE SET \
         line_count=sqb_run_output_streams.line_count+excluded.line_count, text_bytes=sqb_run_output_streams.text_bytes+excluded.text_bytes, \
         mark_count=sqb_run_output_streams.mark_count+excluded.mark_count",
        json_rows(postgres, 2, STREAM_COLUMNS)),
        vec![Parameter::Id(run_id), Parameter::Json(Value::Array(stream_rows))]).await?;
    Ok(transaction)
}

/// The rows of the JSON array bound at `position` as a table `j` of `columns`; it ends in a `WHERE`, so an insert from it may add `ON CONFLICT`.
fn json_rows(postgres: bool, position: usize, columns: &[(&str, &str)]) -> String {
    if postgres {
        let fields: Vec<String> = columns
            .iter()
            .map(|(name, kind)| format!("{name} {kind}"))
            .collect();
        format!(
            "jsonb_to_recordset(CAST(${position} AS JSONB)) AS j({}) WHERE true",
            fields.join(", ")
        )
    } else {
        let fields: Vec<String> = columns
            .iter()
            .map(|(name, _)| format!("json_extract(value, '$.{name}') AS {name}"))
            .collect();
        format!(
            "(SELECT {} FROM json_each(${position})) AS j WHERE true",
            fields.join(", ")
        )
    }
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
            "SELECT c.chunk, c.text_bytes, c.object_key, CAST(COALESCE((SELECT SUM(s.line_count) FROM sqb_run_output_segments s \
             WHERE s.run_id=c.run_id AND s.chunk=c.chunk), 0) AS BIGINT) AS lines FROM sqb_run_output_chunks c JOIN sqb_run_output o ON o.run_id=c.run_id \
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
            "DELETE FROM sqb_run_output_marks WHERE run_id=$1 AND EXISTS (SELECT 1 FROM sqb_run_output_segments s \
             WHERE s.run_id=$1 AND s.chunk=$2 AND s.node_key=sqb_run_output_marks.node_key \
             AND sqb_run_output_marks.node_line>=s.node_line AND sqb_run_output_marks.node_line<s.node_line+s.line_count)",
            "DELETE FROM sqb_run_output_segments WHERE run_id=$1 AND chunk=$2",
            "DELETE FROM sqb_run_output_chunks WHERE run_id=$1 AND chunk=$2",
        ] {
            (transaction, _) = query(
                transaction,
                sql,
                vec![Parameter::Id(run_id), Parameter::Integer(chunk)],
            )
            .await?;
        }
        (transaction, _) = query(transaction,
            "UPDATE sqb_run_output SET tail_bytes=tail_bytes-$2, omitted_bytes=omitted_bytes+$2, omitted_lines=omitted_lines+$3 WHERE run_id=$1",
            vec![Parameter::Id(run_id), Parameter::Integer(bytes), Parameter::Integer(lines)]).await?;
        dropped.push(key);
    }
}

fn integer(value: u64) -> Result<i64, ControlError> {
    i64::try_from(value)
        .map_err(|_| ControlError::Invalid("run output counter is out of range".into()))
}
