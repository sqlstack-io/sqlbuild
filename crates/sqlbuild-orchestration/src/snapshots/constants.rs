//! Snapshot retention keeps recent publications per location and target, collected in small batches.

use crate::discovered_sets::constants::{DISCOVERED_ASSETS_DOCUMENT, DISCOVERED_DOCUMENT};
use dagnet_store::store::models::UnreadableWording;

pub(crate) const DEFAULT_SNAPSHOT_RETENTION_COUNT: u16 = 10;
pub(crate) const SNAPSHOT_RETENTION_BATCH: usize = 10;
pub(crate) const CONTENT_HASH_CHUNK: usize = 500;
/// Nodes a whole-snapshot read decodes per page, each page read in its own short transaction.
pub(crate) const SNAPSHOT_NODE_PAGE: usize = 250;
/// The memory, in MiB, that whole-snapshot reads may decode into at once; a read that would exceed it waits.
pub(crate) const SNAPSHOT_DECODE_BUDGET_MIB: u32 = 512;
/// A definition's decoded size, estimated as this many times its compressed size.
pub(crate) const DECODED_BODY_EXPANSION: u64 = 24;
/// Estimated decoded bytes of snapshots kept for every reader to share, the least recently used dropped first.
pub(crate) const DEFAULT_SNAPSHOT_CACHE_BYTES: u64 = 512 * 1024 * 1024;
/// Decoded snapshots the cache keeps however large they are, so two targets read in turn never decode each other away.
pub(crate) const SNAPSHOT_CACHE_KEPT: usize = 2;
/// How often the server logs what the decoded-snapshot cache did, when it did anything.
pub(crate) const SNAPSHOT_CACHE_SUMMARY_SECONDS: u64 = 300;

/// `{node_key: {column: {"expression_range": [start, end], "description": text}}, "descriptions": {node_key: text}}`, each key optional; readers skip unknown column keys.
pub(crate) const COLUMNS_DOCUMENT: &str = "columns";
/// The `columns` document key holding each model's own description; node keys have a kind prefix, so none is named this.
pub const DESCRIPTIONS_KEY: &str = "descriptions";
/// How long a publication waits for the server, which stores a large snapshot well past 30 s.
pub(crate) const PUBLISH_TIMEOUT_SECONDS: u64 = 300;
/// The target's non-secret connection settings, a `ConnectionDetails`.
pub const CONNECTION_DOCUMENT: &str = "connection";
/// Each published job's definition, by name.
pub(crate) const JOBS_DOCUMENT: &str = "jobs";
/// The janitor's retention days and state-history versions as the project sets them, after defaults.
pub const JANITOR_DOCUMENT: &str = "janitor";
/// The project's variables for the target, a `PublishedVariables`.
pub const VARIABLES_DOCUMENT: &str = "variables";
/// Each job's, group's and trigger's source as written, a `PublishedDeclarations`.
pub const DECLARATIONS_DOCUMENT: &str = "declarations";
/// Snapshot document kinds: per-snapshot metadata that never changes a node hash or node change.
pub(crate) const SNAPSHOT_DOCUMENT_KINDS: [&str; 13] = [
    JOBS_DOCUMENT,
    JANITOR_DOCUMENT,
    VARIABLES_DOCUMENT,
    DECLARATIONS_DOCUMENT,
    "groups",
    "triggers",
    "roles",
    "lineage",
    COLUMNS_DOCUMENT,
    "providers",
    CONNECTION_DOCUMENT,
    DISCOVERED_DOCUMENT,
    DISCOVERED_ASSETS_DOCUMENT,
];
/// Connection keys that may name the signed-in user, in preference order.
pub(crate) const USER_KEYS: [&str; 3] = ["user", "username", "login"];
/// Connection keys that may name the server, in preference order.
pub(crate) const HOST_KEYS: [&str; 3] = ["host", "server_hostname", "server"];
/// Connection keys that may name the default database, in preference order.
pub(crate) const DATABASE_KEYS: [&str; 4] = ["database", "dbname", "catalog", "project"];
/// Adapters whose connection names a local database file, and the key that names it.
pub(crate) const FILE_DATABASE_KEYS: [(&str, &str); 2] =
    [("duckdb", "database"), ("sqlite", "path")];
/// Snowflake `authenticator` values by the sign-in method they name; others are shown as they are.
pub(crate) const AUTHENTICATOR_METHODS: [(&str, &str); 7] = [
    ("snowflake", "password"),
    ("snowflake_jwt", "key_pair"),
    ("externalbrowser", "external_browser"),
    ("oauth", "oauth"),
    ("oauth_authorization_code", "oauth"),
    ("oauth_client_credentials", "oauth"),
    ("programmatic_access_token", "token"),
];
/// Keys whose presence names the sign-in method when no authenticator does, in preference order.
pub(crate) const CREDENTIAL_KEY_METHODS: [(&str, &str); 7] = [
    ("private_key", "key_pair"),
    ("private_key_path", "key_pair"),
    ("private_key_file", "key_pair"),
    ("token", "token"),
    ("access_token", "token"),
    ("credentials_path", "service_account"),
    ("password", "password"),
];

/// The first location and target with snapshots, in index order.
pub(crate) const FIRST_SNAPSHOT_TARGET: &str =
    "SELECT location_id, target FROM sqb_snapshots ORDER BY location_id, target LIMIT 1";
/// The next location and target with snapshots after `($1, $2)`, in index order.
pub(crate) const NEXT_SNAPSHOT_TARGET: &str = "SELECT location_id, target FROM sqb_snapshots \
    WHERE (location_id, target) > ($1, $2) ORDER BY location_id, target LIMIT 1";
/// Up to `$5` snapshots of one location `$1` and target `$2` after generation `$3`, oldest first, that at least `$4` newer generations follow, each with whether a current snapshot, run, job, trigger or location work still references it. The bound reads one index position, so a page costs the same however many snapshots the target holds.
pub(crate) const SNAPSHOT_CANDIDATES: &str = "SELECT s.snapshot_id, s.generation, \
    CASE WHEN EXISTS (SELECT 1 FROM sqb_current_snapshots c WHERE c.location_id=$1 AND c.target=$2 AND c.snapshot_id=s.snapshot_id) \
    OR EXISTS (SELECT 1 FROM sqb_runs r WHERE r.snapshot_id=s.snapshot_id) \
    OR EXISTS (SELECT 1 FROM sqb_jobs j WHERE j.snapshot_id=s.snapshot_id) \
    OR EXISTS (SELECT 1 FROM sqb_triggers t WHERE t.snapshot_id=s.snapshot_id) \
    OR EXISTS (SELECT 1 FROM sqb_triggers t WHERE t.removed_in_snapshot_id=s.snapshot_id) \
    OR EXISTS (SELECT 1 FROM sqb_location_work w WHERE w.snapshot_id=s.snapshot_id) \
    THEN 1 ELSE 0 END AS referenced FROM sqb_snapshots s \
    WHERE s.location_id=$1 AND s.target=$2 AND s.generation>$3 \
    AND s.generation<=(SELECT n.generation FROM sqb_snapshots n WHERE n.location_id=$1 AND n.target=$2 \
        ORDER BY n.generation DESC LIMIT 1 OFFSET $4) \
    ORDER BY s.generation LIMIT $5";

/// Content-addressed bodies of the expiring snapshots, removed once nothing else references them.
pub(crate) const CONTENT: [((&str, &str), &str, &str); 3] = [
    (
        ("sqb_snapshot_nodes", "node_hash"),
        "sqb_node_definitions",
        "",
    ),
    (
        ("sqb_source_links", "text_hash"),
        "sqb_source_texts",
        " AND NOT EXISTS (SELECT 1 FROM sqb_warehouse_fingerprints f \
         WHERE f.definition_text_hash=sqb_source_texts.text_hash)",
    ),
    (
        ("sqb_snapshot_documents", "document_hash"),
        "sqb_documents",
        "",
    ),
];
/// The content-addressed tables a publication's bodies go in, with their hash columns: node definitions, source texts and documents, in the order `snapshot_bodies` lists them.
pub(crate) const BODY_TABLES: [(&str, &str); 3] = [
    ("sqb_node_definitions", "node_hash"),
    ("sqb_source_texts", "text_hash"),
    ("sqb_documents", "document_hash"),
];
/// Node kinds a build writes when they are selected.
pub(crate) const WRITER_NODE_KINDS: [&str; 4] = ["model", "seed", "udf", "table_fn"];
/// Graph kinds in the order the CLI builds its project graph: models, sources, seeds, functions, loads, then model sinks.
pub(crate) const GRAPH_KINDS: [&str; 7] =
    ["model", "source", "seed", "udf", "table_fn", "load", "sink"];
/// Node kinds every build of a node that calls one plans, as the planner adds them to each selection it resolves.
pub(crate) const FUNCTION_NODE_KINDS: [&str; 2] = ["udf", "table_fn"];
pub(crate) const MODEL_NODE_KIND: &str = "model";
pub(crate) const SOURCE_NODE_KIND: &str = "source";
pub(crate) const AUDIT_NODE_KIND: &str = "audit";
pub(crate) const SOURCE_KEY_PREFIX: &str = "source:";
/// A source with a non-null loader here is managed, so automatic source loading writes it.
pub(crate) const LOADER_POINTER: &str = "/entry/loader";
/// Source writers a loading build of the node plans beyond its `deps`: hook and audit reads, loader chains.
pub(crate) const LOADS_FIELD: &str = "loads";
/// The frozen setting for `--no-load-sources`; `false` stops a build loading sources its models read.
pub(crate) const LOAD_SOURCES_SETTING: &str = "load_sources";
/// The job setting that runs the job's nodes on a warehouse of its own.
pub(crate) const JOB_WAREHOUSE_SETTING: &str = "warehouse";
/// The command group a job's own warehouse belongs to.
pub(crate) const BUILD_WAREHOUSE_GROUP: &str = "build";

/// Snapshots whose documents one statement reads.
pub(crate) const SNAPSHOTS_PER_STATEMENT: usize = 100;

/// Why a run whose pinned snapshot no longer decodes fails on its own.
pub(crate) const UNREADABLE_SNAPSHOT: &str = "this run's snapshot was published by an earlier SQLBuild release and can't be read; rerun it after its location publishes again";
/// The reason a queued run whose own stored record no longer decodes ends failed, followed by the decode error.
pub(crate) const RUN_RECORD_UNREADABLE: &str = "run_record_unreadable";
/// Why a request that reads a published snapshot that no longer decodes, such as a job page, a group run request or an ad hoc plan, fails on its own.
pub(crate) const UNREADABLE_PUBLICATION: &str = "this location's published snapshot came from an earlier SQLBuild release and this server can't read it; it works again after the location publishes again";
/// How SQLBuild tells people a snapshot no longer decodes: for a run that reads it, and for any other request.
pub(crate) const UNREADABLE_WORDING: UnreadableWording = UnreadableWording {
    run: UNREADABLE_SNAPSHOT,
    request: UNREADABLE_PUBLICATION,
};
