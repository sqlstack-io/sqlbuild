//! Exact definitions survive semantic-hash reuse, page retries and mirror rebuilds.

use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::control_store::tests::fault_helpers::{install_fault, remove_fault};
use crate::control_store::tests::fault_types::TransactionFault;
use crate::platform::models::{LocationHealthReport, LocationWorkClient};
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::warehouse_metadata::constants::MAX_HISTORY_PAGE_RECORDS;
use crate::warehouse_metadata::models::{MetadataBatch, WarehouseWatermarkRead};
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decompress::decompress;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

pub(crate) async fn fingerprint_history(
    store: &ControlStore,
    outbound: &LocationWorkClient,
    (session_id, preview_session_id): (Uuid, Uuid),
    (client, freshness_url, bearer): (&Client, &str, &str),
) {
    let url = freshness_url.replace("source-freshness", "fingerprints");
    let variants_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../benchmarks/duckshop/edge_cases/orchestration/fingerprint_definition_variants.json",
    );
    let variants: Value =
        serde_json::from_str(&std::fs::read_to_string(variants_path).expect("DuckShop fixture"))
            .expect("DuckShop semantic-equivalence case");
    let definition = variants["definitions"][0]["sql"].as_str().expect("SQL");
    let variant = variants["definitions"][1]["sql"]
        .as_str()
        .expect("variant SQL");
    // Independently established with the public native hash function; raw UTF-8 differs.
    let semantic = variants["semantic_hash"].as_str().expect("semantic hash");
    let record = json!({
        "event_id": "warehouse-fingerprint-1", "state_database": null, "state_schema": "main",
        "node_type": "model", "node_name": "orders", "target_database": null,
        "target_schema": "main", "target_name": "orders", "run_id": "external-command-1",
        "definition_hash": semantic, "version_hash": "version-1", "schema_fingerprint": "schema-1",
        "definition": definition, "metadata_json": "{\"audit\":1}", "ts": "2026-01-01T10:00:00Z",
    });
    let mut other = record.clone();
    other["event_id"] = json!("warehouse-fingerprint-2");
    other["run_id"] = json!("external-command-2");
    other["definition"] = json!(variant);
    let mut legacy = record.clone();
    legacy.as_object_mut().expect("record").remove("event_id");
    legacy["run_id"] = json!("legacy-command");
    let mut legacy_null = legacy.clone();
    legacy_null["event_id"] = Value::Null;
    legacy_null["ts"] = json!("2026-01-01T11:00:00+01:00");
    let mut page = vec![record.clone(); 100];
    page[1] = other;
    page[2] = legacy;
    page[3] = legacy_null.clone();
    legacy_null["ts"] = json!("2026-01-01T10:00:00.000001Z");
    page[4] = legacy_null;
    let batch =
        json!({"kind": "fingerprints", "session_id": session_id, "generation": 1, "records": page});
    let typed: MetadataBatch = serde_json::from_value(batch.clone()).expect("typed page");
    for expected in [true, false] {
        assert_eq!(
            outbound
                .sync_metadata("development", &typed)
                .await
                .expect("sync")
                .applied,
            expected
        );
    }
    let before = mirrored_fingerprints(store).await;
    assert_eq!(
        before.len(),
        4,
        "replay and absent/NULL legacy IDs deduplicate"
    );
    let mut texts = Vec::new();
    let mut hashes = std::collections::BTreeSet::new();
    let mut source_ids = std::collections::BTreeSet::new();
    for row in &before {
        assert_eq!(row["record_json"]["definition_hash"], semantic);
        assert!(
            row["record_json"].get("definition").is_none(),
            "event holds a reference, not another body"
        );
        hashes.insert(row["definition_text_hash"].as_str().expect("hash"));
        source_ids.insert(row["source_event_id"].as_str().expect("source ID"));
        texts
            .push(String::from_utf8(decompress(&row["body"]).expect("decompress")).expect("UTF-8"));
    }
    texts.sort();
    assert_eq!(texts, [variant, definition, definition, definition]);
    assert_eq!(
        source_ids,
        std::collections::BTreeSet::from([
            "warehouse-fingerprint-1",
            "warehouse-fingerprint-2",
            "39e801c87fb3856345ca8ff4b4581edcd4439d8688c5fb399ac331948a004287",
            "ac87eafefb99f262e0304fb1f5ec891a820af7ff9cdf1e97f44306861ffbbb18",
        ])
    );
    assert_eq!(
        hashes,
        std::collections::BTreeSet::from([
            variants["definitions"][0]["text_hash"]
                .as_str()
                .expect("hash"),
            variants["definitions"][1]["text_hash"]
                .as_str()
                .expect("hash"),
        ])
    );
    let mut stale = batch.clone();
    stale["generation"] = json!(2);
    let mut oversized = batch.clone();
    oversized["records"] = json!(vec![record.clone(); MAX_HISTORY_PAGE_RECORDS + 1]);
    let mut blank = batch.clone();
    blank["records"][0]["event_id"] = json!(" ");
    let mut foreign = batch.clone();
    foreign["session_id"] = json!(Uuid::now_v7());
    for (endpoint, body, status) in [
        (url.clone(), stale, StatusCode::CONFLICT),
        (url.clone(), oversized, StatusCode::BAD_REQUEST),
        (url.clone(), blank, StatusCode::BAD_REQUEST),
        (url.clone(), foreign, StatusCode::BAD_REQUEST),
        (
            url.replace(
                &outbound.location_id.to_string(),
                &Uuid::now_v7().to_string(),
            ),
            batch.clone(),
            StatusCode::FORBIDDEN,
        ),
    ] {
        assert_eq!(
            client
                .post(endpoint)
                .bearer_auth(bearer)
                .header(
                    crate::releases::constants::VERSION_HEADER,
                    crate::releases::constants::TEST_RELEASE
                )
                .json(&body)
                .send()
                .await
                .expect("rejected page")
                .status(),
            status
        );
    }
    assert_eq!(
        client
            .post(&url)
            .json(&batch)
            .send()
            .await
            .expect("anonymous")
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let fault = TransactionFault {
        description: "fingerprint event and definition page roll back together",
        table: "sqb_warehouse_fingerprints",
        operation: "INSERT",
        condition: "WHEN NEW.record_json->>'node_name'='inventory'",
        sqlite_body: "SELECT RAISE(ABORT, 'injected fingerprint failure')",
        postgres_body: "RAISE EXCEPTION 'injected fingerprint failure'",
    };
    let mut first = record.clone();
    first["event_id"] = json!("new-fingerprint-1");
    first["definition"] = json!("select product_id from products");
    let mut second = first.clone();
    second["event_id"] = json!("new-fingerprint-2");
    second["node_name"] = json!("inventory");
    second["definition"] = json!("select inventory_id from inventory");
    let additional = json!({"kind": "fingerprints", "session_id": session_id, "generation": 1, "records": [first, second]});
    let bodies_before = source_bodies(store).await;
    install_fault(store, &fault).await;
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(bearer)
            .header(
                crate::releases::constants::VERSION_HEADER,
                crate::releases::constants::TEST_RELEASE
            )
            .json(&additional)
            .send()
            .await
            .expect("faulted page")
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    remove_fault(store, &fault).await;
    assert_eq!(
        mirrored_fingerprints(store).await,
        before,
        "no partial events"
    );
    assert_eq!(
        source_bodies(store).await,
        bodies_before,
        "no orphan definitions"
    );
    // Rebuild from an empty mirror, including its unshared exact-content bodies.
    let (transaction, _) = query(
        begin(store, TransactionMode::Write).await.expect("write"),
        "DELETE FROM sqb_warehouse_fingerprints",
        vec![],
    )
    .await
    .expect("wipe mirror");
    let (transaction, _) = query(transaction,
        "DELETE FROM sqb_source_texts WHERE NOT EXISTS (SELECT 1 FROM sqb_snapshot_sources s WHERE s.text_hash=sqb_source_texts.text_hash)",
        vec![]).await.expect("wipe unshared bodies");
    commit(transaction).await.expect("commit rebuild start");
    assert!(
        outbound
            .sync_metadata("development", &typed)
            .await
            .expect("resync")
            .applied
    );
    assert_eq!(
        mirrored_fingerprints(store).await,
        before,
        "same identities, facts and exact SQL after resync"
    );
    assert_eq!(
        source_bodies(store).await,
        bodies_before,
        "same deduplicated body set"
    );
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(bearer)
            .header(
                crate::releases::constants::VERSION_HEADER,
                crate::releases::constants::TEST_RELEASE
            )
            .json(&additional)
            .send()
            .await
            .expect("retry faulted page")
            .json::<Value>()
            .await
            .expect("reply"),
        json!({"applied": true})
    );
    // Review ownership markers are supported warehouse rows with intentionally empty hashes/SQL.
    let mut marker = record.clone();
    marker["event_id"] = json!("warehouse-review-marker");
    for (key, value) in variants["review_marker"]
        .as_object()
        .expect("marker")
        .iter()
    {
        marker[key] = value.clone();
    }
    let marker: MetadataBatch = serde_json::from_value(json!({"kind":"fingerprints",
        "session_id": session_id, "generation": 1, "records": [marker],
    }))
    .expect("review marker page");
    assert!(
        outbound
            .sync_metadata("development", &marker)
            .await
            .expect("review marker sync")
            .applied
    );
    let rows = mirrored_fingerprints(store).await;
    let marker = rows
        .iter()
        .find(|row| row["source_event_id"] == "warehouse-review-marker")
        .expect("stored marker");
    assert_eq!(marker["record_json"]["definition_hash"], "");
    assert_eq!(decompress(&marker["body"]).expect("marker definition"), b"");
    let bodies = source_bodies(store).await;
    let mut scoped = record.clone();
    scoped["state_schema"] = json!("reporting");
    let mut other_database = record.clone();
    other_database["state_database"] = json!("analytics");
    let scoped: MetadataBatch = serde_json::from_value(json!({"kind":"fingerprints",
        "session_id": session_id, "generation": 1, "records": [scoped, other_database],
    }))
    .expect("physical scopes");
    assert!(
        outbound
            .sync_metadata("development", &scoped)
            .await
            .expect("distinct physical scopes")
            .applied
    );
    let preview: MetadataBatch = serde_json::from_value(json!({"kind":"fingerprints",
        "session_id": preview_session_id, "generation": 1, "records": [record],
    }))
    .expect("preview target");
    assert!(
        outbound
            .sync_metadata("preview", &preview)
            .await
            .expect("distinct target scope")
            .applied
    );
    let after = mirrored_fingerprints(store).await;
    assert_eq!(
        after.len(),
        10,
        "identical source IDs in other physical/target scopes are independent"
    );
    assert_eq!(
        source_bodies(store).await,
        bodies,
        "scopes share identical definition bytes"
    );
    migrate_store(store).await.expect("warm migration");
    assert_eq!(
        mirrored_fingerprints(store).await,
        after,
        "warm migration preserves imported history"
    );
    for (kind, database, schema, target, reader, expected) in [
        (
            "fingerprints",
            None,
            "main",
            "development",
            session_id,
            Some("2026-01-01T10:00:00.000001Z"),
        ),
        (
            "fingerprints",
            Some("analytics"),
            "main",
            "development",
            session_id,
            Some("2026-01-01T10:00:00Z"),
        ),
        (
            "fingerprints",
            None,
            "reporting",
            "development",
            session_id,
            Some("2026-01-01T10:00:00Z"),
        ),
        (
            "fingerprints",
            None,
            "main",
            "preview",
            preview_session_id,
            Some("2026-01-01T10:00:00Z"),
        ),
        (
            "source_freshness",
            None,
            "main",
            "development",
            session_id,
            Some("2026-01-01T11:00:00Z"),
        ),
        (
            "source_freshness",
            Some("analytics"),
            "main",
            "development",
            session_id,
            None,
        ),
        (
            "fingerprints",
            None,
            "missing",
            "development",
            session_id,
            None,
        ),
    ] {
        let request: WarehouseWatermarkRead = serde_json::from_value(json!({
            "kind": kind, "session_id": reader, "generation": 1,
            "location": {"database": database, "schema": schema},
        }))
        .expect("watermark request");
        assert_eq!(
            serde_json::to_value(
                outbound
                    .metadata_watermark(target, &request)
                    .await
                    .expect("durable scoped watermark")
            )
            .expect("watermark"),
            json!(expected)
        );
    }
    let watermark_url = format!("{freshness_url}/watermark");
    let request = json!({"kind": "fingerprints", "session_id":session_id,"generation":1,
        "location":{"database":null,"schema":"main"}});
    for (endpoint, mut body, status, field, value) in [
        (
            watermark_url.clone(),
            request.clone(),
            StatusCode::CONFLICT,
            "generation",
            json!(2),
        ),
        (
            watermark_url.clone(),
            request.clone(),
            StatusCode::BAD_REQUEST,
            "session_id",
            json!(preview_session_id),
        ),
        (
            watermark_url.clone(),
            request.clone(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "kind",
            json!("arbitrary_table"),
        ),
        (
            watermark_url.replace(
                &outbound.location_id.to_string(),
                &Uuid::now_v7().to_string(),
            ),
            request.clone(),
            StatusCode::FORBIDDEN,
            "generation",
            json!(1),
        ),
    ] {
        body[field] = value;
        assert_eq!(
            client
                .post(endpoint)
                .bearer_auth(bearer)
                .header(
                    crate::releases::constants::VERSION_HEADER,
                    crate::releases::constants::TEST_RELEASE
                )
                .json(&body)
                .send()
                .await
                .expect("fenced watermark")
                .status(),
            status
        );
    }
    assert_eq!(
        client
            .post(watermark_url)
            .json(&request)
            .send()
            .await
            .expect("anonymous watermark")
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let health_url = format!(
        "{}/health",
        freshness_url
            .split("/targets/")
            .next()
            .expect("location URL")
    );
    for failure in [None, Some("watermark"), Some("read"), Some("delivery")] {
        let report: LocationHealthReport = serde_json::from_value(json!({
            "event_id":Uuid::now_v7(), "session_id":session_id, "target":"development",
            "health":{"kind":"warehouse_sync", "generation":1,
                "location":{"database":null,"schema":"main"},"table":"fingerprints",
                "failure":failure,"records_sent":17,"elapsed_millis":43},
        }))
        .expect("bounded sync health");
        for applied in [true, false] {
            assert_eq!(
                outbound
                    .report_health(&report)
                    .await
                    .expect("report health"),
                applied
            );
        }
        let observations: Vec<Value> = client
            .get(&health_url)
            .bearer_auth(bearer)
            .header(
                crate::releases::constants::VERSION_HEADER,
                crate::releases::constants::TEST_RELEASE,
            )
            .send()
            .await
            .expect("health read")
            .error_for_status()
            .expect("authorized health")
            .json()
            .await
            .expect("health observations");
        assert_eq!(
            observations
                .iter()
                .filter(|row| row["report"] == json!(report))
                .count(),
            1,
            "exact retries preserve one historical health observation"
        );
        let mut invalid = json!(report);
        invalid["event_id"] = json!(Uuid::now_v7());
        invalid["health"]["generation"] = json!(2);
        assert_eq!(
            client
                .post(&health_url)
                .bearer_auth(bearer)
                .header(
                    crate::releases::constants::VERSION_HEADER,
                    crate::releases::constants::TEST_RELEASE
                )
                .json(&invalid)
                .send()
                .await
                .expect("unpublished sync health")
                .status(),
            StatusCode::BAD_REQUEST
        );
        invalid["health"]["generation"] = json!(1);
        invalid["health"]["failure"] = json!("unbounded exception text");
        assert_eq!(
            client
                .post(&health_url)
                .bearer_auth(bearer)
                .header(
                    crate::releases::constants::VERSION_HEADER,
                    crate::releases::constants::TEST_RELEASE
                )
                .json(&invalid)
                .send()
                .await
                .expect("closed failure vocabulary")
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}

/// Sync-due answers only the fenced reader's own location and target, with nothing but two times.
pub(crate) async fn sync_due_scope(
    store: &ControlStore,
    (session_id, preview_session_id): (Uuid, Uuid),
    (client, url, bearer): (&Client, &str, &str),
) {
    let ended_at = "2026-01-01T09:00:00Z";
    let run_id = Uuid::now_v7();
    let (transaction, _) = query(begin(store, TransactionMode::Write).await.expect("write"),
        "INSERT INTO sqb_runs (run_id,location_id,target,snapshot_id,kind,origin,root_run_id,requested_by,\
         selection_json,request_json,write_set_digest,status,queued_at,ended_at,node_counts_json,last_event_storage_id) \
         SELECT $1,location_id,target,snapshot_id,'adhoc','manual',$2,'test-admin',$3,$4,'','success',$5,$6,$7,0 \
         FROM sqb_current_snapshots WHERE target='preview'",
        vec![Parameter::Id(run_id), Parameter::Id(run_id), Parameter::Json(json!([])), Parameter::Json(json!({})),
            Parameter::Time(ended_at.parse().expect("time")), Parameter::Time(ended_at.parse().expect("time")),
            Parameter::Json(json!({}))]).await.expect("preview run");
    commit(transaction).await.expect("close write");
    let due_url = format!("{url}/sync-due");
    let preview_url = due_url.replace("/development/", "/preview/");
    let body =
        |session: Uuid, generation: i64| json!({"session_id": session, "generation": generation});
    for (endpoint, session, expected) in [
        (&due_url, session_id, Value::Null),
        (&preview_url, preview_session_id, json!(ended_at)),
    ] {
        let reply: Value = client
            .post(endpoint)
            .bearer_auth(bearer)
            .header(
                crate::releases::constants::VERSION_HEADER,
                crate::releases::constants::TEST_RELEASE,
            )
            .json(&body(session, 1))
            .send()
            .await
            .expect("sync due")
            .json()
            .await
            .expect("sync due reply");
        let fields = reply.as_object().expect("object");
        let mut keys: Vec<_> = fields.keys().collect();
        keys.sort();
        assert_eq!(keys, ["now", "runs_ended_at", "state_history_versions"]);
        let ended = fields["runs_ended_at"]
            .as_str()
            .map(|time| time.parse::<chrono::DateTime<chrono::Utc>>().expect("time"));
        let wanted = expected.as_str().map(|time| time.parse().expect("time"));
        assert_eq!(ended, wanted, "another target's runs never count");
    }
    let other_location = due_url.replace(
        url.split('/').nth(5).expect("location id"),
        &Uuid::now_v7().to_string(),
    );
    for (endpoint, request, status) in [
        (&due_url, body(session_id, 0), StatusCode::CONFLICT),
        (
            &due_url,
            body(preview_session_id, 1),
            StatusCode::BAD_REQUEST,
        ),
        (&preview_url, body(session_id, 1), StatusCode::BAD_REQUEST),
        (&other_location, body(session_id, 1), StatusCode::FORBIDDEN),
    ] {
        assert_eq!(
            client
                .post(endpoint)
                .bearer_auth(bearer)
                .header(
                    crate::releases::constants::VERSION_HEADER,
                    crate::releases::constants::TEST_RELEASE
                )
                .json(&request)
                .send()
                .await
                .expect("refused sync due")
                .status(),
            status,
            "{endpoint} {request}"
        );
    }
    assert_eq!(
        client
            .post(&due_url)
            .json(&body(session_id, 1))
            .send()
            .await
            .expect("anonymous sync due")
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

async fn mirrored_fingerprints(store: &ControlStore) -> Vec<Value> {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let select = format!(
        "SELECT f.event_id,f.source_event_id,f.definition_text_hash,f.record_json,{} AS body FROM sqb_warehouse_fingerprints f \
         JOIN sqb_source_texts t ON t.text_hash=f.definition_text_hash ORDER BY f.event_id",
        transaction.hex_column("t.body"),
    );
    let (transaction, rows) = query(transaction, &select, vec![])
        .await
        .expect("mirrored definitions");
    commit(transaction).await.expect("close read");
    rows.into_iter()
        .map(|row| serde_json::to_value(row).expect("row"))
        .collect()
}

async fn source_bodies(store: &ControlStore) -> Vec<Value> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Read).await.expect("read"),
        "SELECT text_hash,body FROM sqb_source_texts ORDER BY text_hash",
        vec![],
    )
    .await
    .expect("immutable bodies");
    commit(transaction).await.expect("close read");
    rows.into_iter()
        .map(|row| serde_json::to_value(row).expect("row"))
        .collect()
}
