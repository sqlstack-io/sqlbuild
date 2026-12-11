-- Recall's server_requests: one row per API request a server recorded, kept by request time. The
-- upgrade creates the view from this release's definition after the last migration.
CREATE TABLE IF NOT EXISTS "recall_server_requests" (
    "request_id" TEXT NOT NULL,
    "requested_at" TIMESTAMPTZ NOT NULL,
    "server_id" TEXT NOT NULL,
    "method" TEXT NOT NULL,
    "route" TEXT NOT NULL,
    "path" TEXT NOT NULL,
    "status" BIGINT,
    "duration_ms" DOUBLE PRECISION NOT NULL,
    "response_bytes" BIGINT,
    "person_id" TEXT,
    "decode_wait_ms" DOUBLE PRECISION NOT NULL,
    "decoded_nodes" BIGINT NOT NULL,
    "decoded_mib" DOUBLE PRECISION NOT NULL,
    "store_statements" BIGINT NOT NULL,
    "store_ms" DOUBLE PRECISION NOT NULL,
    "snapshot_id" TEXT,
    "target" TEXT,
    "invocation_id" TEXT COLLATE "C" NOT NULL,
    "invocation_started_at" TIMESTAMPTZ NOT NULL,
    "schema_version" BIGINT NOT NULL,
    "producer_version" TEXT NOT NULL,
    "ingested_at" TIMESTAMPTZ NOT NULL,
    "content_hash" TEXT NOT NULL,
    UNIQUE ("request_id")
);

CREATE INDEX IF NOT EXISTS "recall_server_requests_requested" ON "recall_server_requests" ("requested_at");
