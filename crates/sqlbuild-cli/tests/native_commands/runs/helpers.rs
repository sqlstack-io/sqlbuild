//! A fake control server that answers `sqb runs` and `sqb logs` in order and records each request's head.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Output};
use std::sync::mpsc;

use serde_json::{Value, json};

pub(crate) const RUN_ID: &str = "0193f3a4-7c1e-7b2a-9d4e-5f6a7b8c9d0e";
const LOCATION_ID: &str = "00000000-0000-0000-0000-000000000001";

/// Run `sqb` with `arguments` against a server answering `answers` in order, with `key` as `SQLBUILD_API_KEY`; its output and each request's head.
pub(crate) fn read_runs(
    key: Option<&str>,
    arguments: &[&str],
    answers: &[(u16, Value)],
) -> (Output, Vec<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind fake server");
    let server = format!("http://{}", listener.local_addr().expect("server address"));
    let answers: Vec<(u16, String)> = answers
        .iter()
        .map(|(status, body)| (*status, body.to_string()))
        .collect();
    let (sent, received) = mpsc::channel();
    std::thread::spawn(move || answer(&listener, &answers, &sent));
    let home = tempfile::tempdir().expect("isolated home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_sqb"));
    command
        .args(arguments)
        .args(["--server", &server, "--location-id", LOCATION_ID])
        .args(["--target", "production"])
        .current_dir(home.path())
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("XDG_DATA_HOME", home.path())
        .env("XDG_STATE_HOME", home.path())
        .env_remove("SQLBUILD_API_KEY");
    command.envs(key.map(|value| ("SQLBUILD_API_KEY", value)));
    let output = command.output().expect("run sqb");
    (output, received.try_iter().collect())
}

fn answer(
    listener: &std::net::TcpListener,
    answers: &[(u16, String)],
    sent: &mpsc::Sender<String>,
) {
    for (status, body) in answers {
        let (stream, _) = listener.accept().expect("accept request");
        let mut reader = BufReader::new(stream);
        let head: Vec<String> = reader
            .by_ref()
            .lines()
            .map(|line| line.expect("request head"))
            .take_while(|line| !line.trim().is_empty())
            .collect();
        sent.send(head.join("\n")).expect("record request");
        write!(
            reader.get_mut(),
            "HTTP/1.1 {status} Answer\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .expect("response");
    }
}

/// A run listing holding one failed run of `orders_job`.
pub(crate) fn listing() -> Value {
    json!({
        "runs": [{
            "run_id": RUN_ID,
            "location_id": LOCATION_ID,
            "target": "production",
            "snapshot_id": "00000000-0000-0000-0000-000000000003",
            "job_key": "orders_job",
            "kind": "job",
            "origin": "schedule",
            "root_run_id": RUN_ID,
            "requested_by": "system:scheduler",
            "priority": 0,
            "rewrite_history": false,
            "status": "failed",
            "queued_at": "2026-12-16T02:00:04Z",
            "started_at": "2026-12-16T02:00:05Z",
            "ended_at": "2026-12-16T02:03:17Z",
            "node_counts_json": {"failed": 1},
            "last_event_storage_id": 7,
        }],
        "unreadable": [],
    })
}

/// A page of the run's last output lines, `texts` in order.
pub(crate) fn output_page(texts: &[&str]) -> Value {
    let count = i64::try_from(texts.len()).expect("line count");
    let rows: Vec<Value> = texts
        .iter()
        .zip(1..)
        .map(|(text, number)| {
            json!({"kind": "line", "line": {"number": number, "node_key": "model:orders",
                "stream": "stdout", "text": text, "at": "2026-12-16T02:01:00Z", "level": null}})
        })
        .collect();
    json!({"rows": rows, "line_count": count, "from": 1, "to": count + 1, "next": null, "previous": null})
}
