-- Recall's server_requests: one row per API request a server recorded, kept by request time. The
-- upgrade creates the view from this release's definition after the last migration.
CREATE TABLE IF NOT EXISTS "recall_server_requests" (
    "request_id" TEXT NOT NULL,
    "requested_at" TEXT NOT NULL,
    "server_id" TEXT NOT NULL,
    "method" TEXT NOT NULL,
    "route" TEXT NOT NULL,
    "path" TEXT NOT NULL,
    "status" INTEGER,
    "duration_ms" REAL NOT NULL,
    "response_bytes" INTEGER,
    "person_id" TEXT,
    "decode_wait_ms" REAL NOT NULL,
    "decoded_nodes" INTEGER NOT NULL,
    "decoded_mib" REAL NOT NULL,
    "store_statements" INTEGER NOT NULL,
    "store_ms" REAL NOT NULL,
    "snapshot_id" TEXT,
    "target" TEXT,
    "invocation_id" TEXT NOT NULL,
    "invocation_started_at" TEXT NOT NULL,
    "schema_version" INTEGER NOT NULL,
    "producer_version" TEXT NOT NULL,
    "ingested_at" TEXT NOT NULL,
    "content_hash" TEXT NOT NULL,
    UNIQUE ("request_id")
);

CREATE INDEX IF NOT EXISTS "recall_server_requests_requested" ON "recall_server_requests" ("requested_at");
