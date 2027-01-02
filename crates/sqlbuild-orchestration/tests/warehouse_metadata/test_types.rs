//! Table cases of the warehouse state a location builds.

use serde_json::Value;

/// A state's cursor `MAX` of orders, newest shop fingerprint runs, consumption row count and version.
pub(crate) type StateAnswers = (Option<String>, Vec<String>, usize, Option<String>);

/// The locations a sync asks to resume in, and the adapter and pause table it resumes for.
pub(crate) struct ResumeLocationsTestCase {
    pub(crate) description: &'static str,
    pub(crate) requested: &'static [(&'static str, Option<&'static str>)],
    pub(crate) dynamic: bool,
    pub(crate) pause_schema: Option<&'static str>,
    /// Each location's schema and quiet token, in order.
    pub(crate) expected_locations: &'static [(&'static str, Option<&'static str>)],
}

/// A served copy and a stored fixture of the same facts, and what both states answer.
pub(crate) struct PreviewStateTestCase {
    pub(crate) description: &'static str,
    pub(crate) served: fn() -> Value,
    pub(crate) stored: fn() -> Value,
    pub(crate) expected_answers: fn() -> StateAnswers,
}

/// A fingerprint page delivered once, or retried in full after its first chunks were committed.
pub(crate) struct RedeliveredPageTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// The page's rows, and how many of them were committed before the retry.
    pub(crate) delivery: (usize, Option<usize>),
    /// The mirrored source ids, whether the last delivery applied anything, and whether the rows match a clean delivery's.
    pub(crate) expected_outcome: (Vec<String>, bool, bool),
}

/// Mirrors one page of a history kind, as that kind's ingestion does.
pub(crate) type IngestPage = for<'a> fn(
    &'a dagnet_store::store::models::ControlStore,
    (uuid::Uuid, &'a str),
    &'a crate::warehouse_metadata::models::MetadataBatch,
) -> futures_util::future::BoxFuture<
    'a,
    Result<
        crate::warehouse_metadata::models::WarehouseSyncResponse,
        dagnet_store::store::errors::ControlError,
    >,
>;

/// One record of a history kind as its location delivers it, the kind's ingestion, and the hash its location gives the typed record.
pub(crate) struct RecordHashTestCase {
    pub(crate) description: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) record: fn() -> Value,
    pub(crate) ingest: IngestPage,
    /// The location's hash of the record as its typed struct.
    pub(crate) expected_hash: fn(&Value) -> String,
}

/// What a reconcile of four janitor events sees, two of them stored before record hashes: the hashes held before and after the location sends one of those again, whether that delivery applied anything, the hashes after the first held one, whether removing one record applied, and the hashes and row count left.
pub(crate) type ReconcileOutcome = (
    Vec<String>,
    bool,
    Vec<String>,
    Vec<String>,
    bool,
    Vec<String>,
    u64,
);

/// A reconcile on one backend, and what it should see given the delivered records' hashes.
pub(crate) struct ReconcileTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// From the hashes of the events a, b and c, in that order, what the reconcile sees.
    pub(crate) expected_outcome: fn(&[String; 3]) -> ReconcileOutcome,
}

/// A reconcile on one backend of a row whose stored hash another release computed, and what it leaves given the delivered records' hashes.
pub(crate) struct SkewedHashTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    /// From the hashes of the events a and b, the hashes held and the rows left.
    pub(crate) expected_outcome: fn(&[String; 2]) -> (Vec<String>, u64),
}

/// A fingerprint page whose delivery was cut off while it queued for the writer behind its own first commit, then sent again.
pub(crate) struct InterruptedPageTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) records: usize,
    /// The rows the cut-off delivery left, whether the retry applied anything, and whether the rows match a clean delivery's.
    pub(crate) expected_outcome: (usize, bool, bool),
}

/// One history kind's page at two sizes, the field that makes each record its own, and its ingestion.
pub(crate) struct IngestPageCostTestCase {
    pub(crate) description: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) record: fn() -> Value,
    pub(crate) distinct: &'static str,
    pub(crate) ingest: IngestPage,
    pub(crate) sizes: (usize, usize),
    /// The scan a page carries: catalog pages must scan a schema, other kinds carry none.
    pub(crate) scan: fn() -> Value,
    /// The writer turns the smaller and the larger page take, and whether both issue the same statements.
    pub(crate) expected_turns_and_same_statements: (usize, usize, bool),
}

/// What ingesting one page cost: its store statements, the write transactions it began, its longest writer hold, and the most CPU time this process used while holding the writer.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct PageCost {
    pub(crate) statements: usize,
    pub(crate) turns: usize,
    pub(crate) hold: std::time::Duration,
    pub(crate) hold_cpu: Option<std::time::Duration>,
}

/// A catalog page's namespace, and the old-name view history the server answers for it.
pub(crate) struct CompatibilityViewsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: crate::control_store::tests::store_test_types::Backend,
    pub(crate) namespace: &'static str,
    /// The move ids answered, sorted.
    pub(crate) expected_moves: &'static [&'static str],
    /// The old-name view step ids answered, sorted.
    pub(crate) expected_steps: &'static [&'static str],
}
