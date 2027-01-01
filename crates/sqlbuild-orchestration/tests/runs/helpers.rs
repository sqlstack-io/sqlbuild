//! Run fixtures exercise native queues and Recall against isolated real databases.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};

use crate::authorization::tests::location_helpers::create_location;
use crate::runs::_helpers::requests::publication::publish_request;
use crate::runs::models::RunListing;
use crate::runs::models::{AdhocCheck, AdhocCheckRequest, AdhocRunRequest, RunCommand, RunRequest};
use crate::runs::tests::test_types::{AdhocCommandTestCase, AdhocPeople};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::{ConnectionDetails, SnapshotInput, SnapshotNode};
use chrono::TimeDelta;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::access::main::administrators::assign_builtin_role::assign_builtin_role;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::access::models::{RoleAssignmentRequest, RoleKey};
use dagnet_auth::credentials::main::identities::create_principal::create_principal;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use dagnet_server::declarations::models::JobConcurrencySlots;
use dagnet_server::runs::main::lifecycle::list_run_nodes::list_run_nodes;
use dagnet_server::runs::main::lifecycle::list_runs_in::list_runs_in;
use dagnet_server::runs::models::{RunKind, RunOrigin};
use dagnet_server::runs::types::RunsListing;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use serde_json::{Value, json};
use sqlbuild_recall::records::main::artifact_rows::artifact_rows;
use sqlbuild_recall::records::main::event_object_row::event_object_row;
use sqlbuild_recall::records::main::output_row::output_row;
use sqlbuild_recall::records::models::{
    ArtifactInput, OutputChunk, OutputStream, RecallRow, RowEnvelope,
};
use uuid::Uuid;

use crate::platform::_helpers::maintenance::retention::prune_run_logs;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunClaim, RunLogRetention};
use crate::runs::tests::claim_helpers::succeed;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::store_recall::main::append_recall::append_recall;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;

pub(crate) async fn request_run(
    store: &ControlStore,
    request: &RunRequest,
) -> Result<bool, ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let (transaction, applied) = publish_request(transaction, request).await?;
    commit(transaction).await?;
    Ok(applied)
}

/// Seed already frozen fixture runs in batches without expanding groups or changing queue order.
pub(crate) async fn request_runs(store: &ControlStore, requests: &[RunRequest]) {
    for batch in requests.chunks(100) {
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let transaction = dagnet_server::runs::main::lifecycle::queue_members::queue_members::<
            crate::runs::models::SqlRunHost,
        >(transaction, batch.iter().collect())
        .await
        .expect("queue fixture runs");
        commit(transaction).await.expect("commit requests");
    }
}

/// The nodes a run selects, as its page reads them: the run's own node rows.
pub(crate) async fn selected_nodes(store: &ControlStore, run_id: Uuid) -> BTreeSet<String> {
    list_run_nodes::<SqlRunHost>(store, run_id)
        .await
        .expect("run nodes")
        .into_iter()
        .map(|node| node.node_key)
        .collect()
}

pub(crate) fn snapshot(location_id: Uuid) -> SnapshotInput {
    SnapshotInput {
        location_id,
        target: "development".into(),
        generation: 1,
        git_revision: None,
        git_dirty: false,
        git_author: None,
        image_id: Some("sha256:synthetic-orders-image".into()),
        environment_hash: "orders-environment".into(),
        sqb_version: crate::releases::constants::TEST_RELEASE.into(),
        nodes: ["customers", "inventory", "orders", "products"]
            .into_iter()
            .map(|name| {
                (
                    name.into(),
                    SnapshotNode {
                        kind: "model".into(),
                        definition: json!({"materialization": "table"}),
                        raw_sql: Some("select 1 as id".into()),
                        compiled_sql: Some("select 1 as id".into()),
                        python_source: None,
                    },
                )
            })
            .collect(),
        documents: BTreeMap::new(),
    }
}

pub(crate) fn request(
    (location_id, snapshot_id): (Uuid, Uuid),
    id: u128,
    priority: i64,
    nodes: &[&str],
) -> RunRequest {
    let selection: BTreeSet<String> = nodes.iter().map(|name| (*name).into()).collect();
    let run_id = Uuid::from_u128(id);
    RunRequest {
        run_id,
        location_id,
        target: "development".into(),
        snapshot_id,
        image_id: Some("sha256:synthetic-orders-image".into()),
        kind: RunKind::Adhoc,
        command: RunCommand::Build,
        origin: RunOrigin::Manual,
        job_key: None,
        parent_run_id: None,
        root_run_id: run_id,
        trigger_id: None,
        tick_id: None,
        rerun_of_run_id: None,
        requested_by: "test-operator".into(),
        priority,
        write_set: selection.clone(),
        selection,
        settings: BTreeMap::new(),
        window: None,
        job_concurrency_limits: BTreeMap::new(),
        narrowing: None,
        jobs: BTreeMap::new(),
        job_settings: BTreeMap::new(),
        retry: None,
        member_attempt: None,
        chain_run_id: None,
        stale_reads: Vec::new(),
        adhoc_group: None,
        member_audits: Default::default(),
        load: false,
        inherited_window: false,
        named_sinks: Default::default(),
    }
}

pub(crate) async fn queue(store: &ControlStore, request: &RunRequest) {
    assert!(
        request_run(store, request)
            .await
            .expect("queue pinned request")
    );
    assert!(
        !request_run(store, request)
            .await
            .expect("retry pinned request")
    );
    let mut changed = request.clone();
    changed.priority += 1;
    assert!(
        request_run(store, &changed).await.is_err(),
        "a reused run ID cannot change its request"
    );
}

/// Rows of `sql` as JSON, read in their own transaction.
pub(crate) async fn rows(
    store: &ControlStore,
    sql: &str,
    parameters: Vec<Parameter>,
) -> Vec<Value> {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, rows) = query(transaction, sql, parameters).await.expect("query");
    commit(transaction).await.expect("commit");
    rows.into_iter().map(|row| json!(row)).collect()
}

/// A JSON column, which SQLite returns as text and PostgreSQL as JSON.
pub(crate) fn json_column(value: &Value) -> Value {
    value.as_str().map_or(value.clone(), |text| {
        serde_json::from_str(text).expect("JSON column")
    })
}

/// A project role that may view and build every node by hand, but not rerun.
const BUILDER_ROLE: &str = "orders_builder";

/// The ad-hoc fixture's snapshot: two models, a seed, a read-only source, a customers source loaded after accounts, and a role that may build by hand.
pub(crate) fn adhoc_snapshot(location_id: Uuid) -> SnapshotInput {
    let mut input = snapshot(location_id);
    input.nodes = [
        "model:orders",
        "model:customers",
        "seed:currencies",
        "source:shop.orders",
    ]
    .into_iter()
    .map(published_node)
    .collect();
    let (key, mut managed) = published_node("source:shop.customers");
    managed.definition =
        json!({"entry": {"loader": "load_customers"}, "loads": ["source:shop.accounts"]});
    input.nodes.insert(key, managed);
    let (key, mut upstream) = published_node("source:shop.accounts");
    upstream.definition = json!({"entry": {"loader": "load_accounts"}});
    input.nodes.insert(key, upstream);
    input
        .nodes
        .get_mut("model:customers")
        .expect("customers model")
        .definition = json!({"materialization": "table", "deps": ["source:shop.customers"]});
    let keys: Vec<String> = input.nodes.keys().cloned().collect();
    input.documents.insert(
        "roles".into(),
        json!({BUILDER_ROLE: {"description": "Build orders by hand", "grants": [
            {"nodes": ["path:"], "permissions": ["view", "run.adhoc"], "resolved_nodes": {"path:": keys}},
        ]}}),
    );
    input
}

/// Two models, a seed, a read-only source, a customers source loaded after accounts and one person per role under test.
pub(crate) async fn adhoc_fixture(
    store: &ControlStore,
    context: &AuditContext,
) -> (Uuid, Uuid, AdhocPeople) {
    let location_id = create_location(store, "orders", "test-owner")
        .await
        .expect("location");
    let published = publish_snapshot(store, &adhoc_snapshot(location_id))
        .await
        .expect("publish");
    let admin = bootstrap_user(store, context, "orders-admin")
        .await
        .expect("administrator");
    let developer = person_with(
        store,
        (context, admin),
        "orders-developer",
        &[BuiltinRole::Developer],
    )
    .await;
    let operator = person_with(
        store,
        (context, admin),
        "orders-operator",
        &[BuiltinRole::Operator],
    )
    .await;
    let stranger = person_with(store, (context, admin), "orders-stranger", &[]).await;
    let builder = person_with(store, (context, admin), "orders-builder", &[]).await;
    assign_builtin_role::<Action>(
        store,
        (context, admin),
        &RoleAssignmentRequest {
            principal_id: builder,
            role: RoleKey::Custom(BUILDER_ROLE.into()),
            location_id: Some(location_id),
            target: None,
            revoke: false,
        },
    )
    .await
    .expect("assign the builder role");
    (
        location_id,
        published.snapshot_id,
        AdhocPeople {
            admin,
            developer,
            operator,
            stranger,
            builder,
        },
    )
}

fn published_node(key: &str) -> (String, SnapshotNode) {
    let kind = key.split_once(':').expect("kind").0;
    (
        key.to_owned(),
        SnapshotNode {
            kind: kind.into(),
            definition: json!({"materialization": "table"}),
            raw_sql: None,
            compiled_sql: Some("select 1 as id".into()),
            python_source: None,
        },
    )
}

pub(crate) async fn person_with(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    name: &str,
    roles: &[BuiltinRole],
) -> Uuid {
    let person = create_principal(store, context, name)
        .await
        .expect("person");
    for role in roles.iter().copied() {
        assign_builtin_role::<Action>(
            store,
            (context, admin),
            &RoleAssignmentRequest {
                principal_id: person,
                role: role.into(),
                location_id: None,
                target: None,
                revoke: false,
            },
        )
        .await
        .expect("assign role");
    }
    person
}

/// The case's command as a dry run in the fixture's location.
pub(crate) fn adhoc_check(
    location_id: Uuid,
    test_case: &AdhocCommandTestCase,
) -> AdhocCheckRequest {
    AdhocCheckRequest {
        location_id,
        target: "development".into(),
        command: test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect(),
        priority: test_case.priority,
    }
}

/// The case's command as a launch with its own run ID.
pub(crate) fn adhoc_launch(
    location_id: Uuid,
    test_case: &AdhocCommandTestCase,
    run_id: Uuid,
) -> AdhocRunRequest {
    let check = adhoc_check(location_id, test_case);
    AdhocRunRequest {
        run_id,
        location_id,
        target: check.target,
        command: check.command,
        reason: test_case.reason.into(),
        priority: test_case.priority,
    }
}

/// What a dry run decided, in the shape the cases name it.
pub(crate) fn check_projection(check: &AdhocCheck) -> Value {
    json!({
        "selection": check.selection,
        "write_set": check.write_set,
        "permissions": check.permissions.iter().map(|permission| json!([permission.action, permission.allowed])).collect::<Vec<Value>>(),
        "error": check.error,
        "launchable": check.launchable,
    })
}

/// Whether a launch applied, or the HTTP status its refusal reaches people with.
pub(crate) fn launch_outcome(result: Result<bool, ControlError>) -> Result<bool, u16> {
    result.map_err(|error| ApiError::from(error).status.as_u16())
}

/// One SQL text every logged run shares.
const SHARED_LOG_SQL: &str = "select order_id from orders";

fn log_envelope(invocation_id: String) -> RowEnvelope {
    RowEnvelope {
        invocation_id,
        invocation_started_at: "2026-01-02T03:04:05Z".into(),
        producer_version: "test".into(),
    }
}

fn log_sql_rows(envelope: &RowEnvelope, sql: &str) -> [RecallRow; 2] {
    artifact_rows(
        envelope,
        &ArtifactInput {
            digest: format!("sha256:{}", sha256_hex(sql.as_bytes())),
            kind: "sql".into(),
            media_type: "text/x-sql".into(),
            content: sql.as_bytes().to_vec(),
            seen_at: "2026-01-02T03:04:05Z".into(),
            ref_id: "statement".into(),
            role: "executed_sql".into(),
            statement_id: Some("statement".into()),
            resource_id: None,
        },
    )
}

/// The claim's output, and a nested session's event and SQL: one text shared by every run, one its own.
fn worker_log(claim: Uuid, index: u128) -> Vec<RecallRow> {
    let worker = log_envelope(format!("worker/{claim}"));
    let session = log_envelope(format!("worker/{claim}/session"));
    let mut rows = vec![output_row(
        &worker,
        &OutputChunk {
            sequence: 0,
            stream: OutputStream::Stdout,
            occurred_at: "2026-01-02T03:04:05Z".into(),
            data: b"building orders\n".to_vec(),
            byte_offset: 0,
            dropped_before: 0,
            omitted: None,
        },
    )];
    rows.push(
        event_object_row(
            &session,
            json!({"event_id": "completed", "event_type": "statement_completed", "schema_version": 1,
                "occurred_at": "2026-01-02T03:04:05Z", "producer": "sqlbuild", "invocation_sequence": 1,
                "statement_id": "statement", "payload": {"duration_ms": 1.5}})
            .as_object()
            .expect("event object"),
        )
        .expect("statement event"),
    );
    rows.extend(log_sql_rows(&session, SHARED_LOG_SQL));
    rows.extend(log_sql_rows(
        &session,
        &format!("select {index} as order_id"),
    ));
    rows
}

/// The worker invocation of run `index`, which its claim names.
pub(crate) fn logged_worker(index: u128) -> String {
    format!(
        "worker/{}",
        Uuid::new_v5(&Uuid::from_u128(index), b"run_claimed")
    )
}

/// Claims ad-hoc run `index` through the scheduler and stores its worker log.
async fn claim_logged_run(
    store: &ControlStore,
    (location, snapshot_id): (Uuid, Uuid),
    lease: &SchedulerLease,
    index: u128,
) -> RunClaim {
    let run_request = request((location, snapshot_id), index, 0, &["orders"]);
    assert!(request_run(store, &run_request).await.expect("request"));
    let claim = claim_next_run::<SqlRunHost>(
        store,
        lease,
        &BTreeMap::new(),
        Some((location, "development")),
    )
    .await
    .expect("claim")
    .expect("queued run");
    let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
    for row in worker_log(claim.claim_id, index) {
        (transaction, _) = append_recall(transaction, &row).await.expect("append");
    }
    commit(transaction).await.expect("commit");
    claim
}

/// Ad-hoc runs 1, 2, ... of `location`, each claimed through the scheduler with a worker log. Runs with hours finish through the worker lifecycle, one at a time because each writes `orders`, and are then dated that many hours ago; the null entries, which come last, keep running. The lease is renewed before each claim, as the scheduler's loop does, so seeding hundreds of runs on a slow machine never outlasts it.
pub(crate) async fn seed_logged_runs(
    store: &ControlStore,
    scope: (Uuid, Uuid),
    ended_hours_ago: &[Value],
) {
    let mut lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let finished: Vec<i64> = ended_hours_ago.iter().filter_map(Value::as_i64).collect();
    for (position, hours) in finished.iter().enumerate() {
        lease = renew_lease(store, &lease).await.expect("renew");
        let claim = claim_logged_run(store, scope, &lease, position as u128 + 1).await;
        succeed(store, &claim).await;
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let ended_at = transaction.now - TimeDelta::hours(*hours);
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET ended_at=$1 WHERE run_id=$2",
            vec![
                Parameter::Time(ended_at),
                Parameter::Id(claim.request.run_id),
            ],
        )
        .await
        .expect("date run");
        commit(transaction).await.expect("commit");
    }
    for position in finished.len()..ended_hours_ago.len() {
        lease = renew_lease(store, &lease).await.expect("renew");
        claim_logged_run(store, scope, &lease, position as u128 + 1).await;
    }
}

/// A published snapshot node of `kind` with only its `definition`.
pub(crate) fn snapshot_node(kind: &str, definition: serde_json::Value) -> SnapshotNode {
    SnapshotNode {
        kind: kind.into(),
        definition,
        raw_sql: None,
        compiled_sql: None,
        python_source: None,
    }
}

/// One slot of each job_concurrency_limit, with a project limit of 100 above every test's server cap, so the caps govern.
pub(crate) fn one_slot_each(job_concurrency_limits: &[&str]) -> serde_json::Value {
    let mut slots = serde_json::Map::new();
    for job_concurrency_limit in job_concurrency_limits {
        slots.insert(
            (*job_concurrency_limit).to_owned(),
            serde_json::json!({"amount": 1, "limit": 100}),
        );
    }
    serde_json::Value::Object(slots)
}

/// `amount` slots of a job concurrency limit whose project limit is `limit`.
pub(crate) fn job_concurrency_slots(amount: u32, limit: u32) -> JobConcurrencySlots {
    JobConcurrencySlots {
        amount: std::num::NonZeroU32::new(amount).expect("positive amount"),
        limit: std::num::NonZeroU32::new(limit).expect("positive limit"),
    }
}

/// IDs that differ by a case's small numbers, so cases read as `target 1, snapshot 2`.
pub(crate) fn cache_id(number: u8) -> Uuid {
    Uuid::from_u128(u128::from(number) + 1)
}

/// The cached publication of `snapshot` in target `scope`, built as `marked(snapshot)`, its mark, and whether this lookup built it.
pub(crate) async fn cache_lookup(
    slots: &std::sync::Mutex<crate::runs::types::SnapshotSlots>,
    (scope, snapshot): (u8, u8),
) -> (u8, bool) {
    let built = std::cell::Cell::new(false);
    let ((), value) = crate::runs::_helpers::lifecycle::publications::cached(
        slots,
        ((cache_id(scope), "development".into()), cache_id(snapshot)),
        (),
        |()| async {
            built.set(true);
            Ok(((), marked(snapshot)))
        },
    )
    .await
    .expect("cached value");
    (mark(&value), built.get())
}

/// An empty publication whose only node key is `mark`, so a lookup shows which build it got.
pub(crate) fn marked(mark: u8) -> crate::snapshots::models::CachedPublication {
    use crate::runs::types::CommandPlanner;
    crate::snapshots::models::CachedPublication {
        prepared: crate::runs::tests::test_types::ExactKeyPlanner
            .prepare(Vec::new(), Default::default()),
        writers: std::collections::BTreeMap::new(),
        node_keys: std::iter::once(mark.to_string()).collect(),
    }
}

/// The mark `marked` gave a publication.
pub(crate) fn mark(publication: &crate::snapshots::models::CachedPublication) -> u8 {
    publication
        .node_keys
        .first()
        .and_then(|key| key.parse().ok())
        .expect("a marked publication")
}

/// A selection evaluation as `(count, page, next offset, refusal message)`.
pub(crate) fn selection_outcome(
    evaluation: &dagnet_server::runs::models::SelectionEvaluation,
) -> (u64, Vec<String>, Option<u32>, Option<String>) {
    (
        evaluation.count,
        evaluation.keys.clone(),
        evaluation.next_offset,
        evaluation
            .error
            .as_ref()
            .map(|problem| problem.message.clone()),
    )
}

/// An expected selection in [`selection_outcome`]'s owned form.
pub(crate) fn owned_selection(
    (count, keys, next, error): crate::runs::tests::test_types::ExpectedSelection,
) -> (u64, Vec<String>, Option<u32>, Option<String>) {
    (
        count,
        keys.iter().map(|key| (*key).to_owned()).collect(),
        next,
        error.map(str::to_owned),
    )
}

/// Give every stored run request the `concurrency_groups` field releases before 0.245 wrote, as a store upgraded from one still holds.
pub(crate) async fn age_stored_requests(store: &ControlStore) {
    for row in rows(
        store,
        "SELECT run_id, request_json FROM sqb_runs",
        Vec::new(),
    )
    .await
    {
        let mut request: Value = json_column(&row["request_json"]);
        request["concurrency_groups"] = json!(["orders"]);
        let run_id: Uuid = serde_json::from_value(row["run_id"].clone()).expect("run ID");
        let transaction = begin(store, TransactionMode::Write).await.expect("write");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET request_json=$1 WHERE run_id=$2",
            vec![Parameter::Json(request), Parameter::Id(run_id)],
        )
        .await
        .expect("age the stored request");
        commit(transaction).await.expect("commit");
    }
}

/// Respell every stored job group run request's kind `group`, as a release before the `job_group` rename wrote it.
pub(crate) async fn respell_stored_group_requests(store: &ControlStore) {
    let stored = rows(
        store,
        "SELECT run_id, request_json FROM sqb_runs WHERE kind='group'",
        Vec::new(),
    )
    .await;
    assert!(!stored.is_empty(), "a job group run is stored");
    for row in stored {
        let mut request: Value = json_column(&row["request_json"]);
        request["kind"] = json!("group");
        let run_id: Uuid = serde_json::from_value(row["run_id"].clone()).expect("run ID");
        let transaction = begin(store, TransactionMode::Write).await.expect("write");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET request_json=$1 WHERE run_id=$2",
            vec![Parameter::Json(request), Parameter::Id(run_id)],
        )
        .await
        .expect("respell the stored request");
        commit(transaction).await.expect("commit");
    }
}

/// Respell a stored member retry's authored request with `group_run_id`, as a release before the `job_group` rename wrote it.
pub(crate) async fn respell_stored_member_retry(store: &ControlStore, run_id: Uuid) {
    let row = rows(
        store,
        "SELECT authored_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await
    .remove(0);
    let mut authored: Value = json_column(&row["authored_json"]);
    let request = authored["request"]
        .as_object_mut()
        .expect("an authored request");
    let group_run_id = request
        .remove("job_group_run_id")
        .expect("the job group run");
    request.insert("group_run_id".into(), group_run_id);
    let transaction = begin(store, TransactionMode::Write).await.expect("write");
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET authored_json=$1 WHERE run_id=$2",
        vec![Parameter::Json(authored), Parameter::Id(run_id)],
    )
    .await
    .expect("respell the stored retry");
    commit(transaction).await.expect("commit");
}

/// Set a queued run's node to `status`, as a worker's report would have left it.
pub(crate) async fn set_node_status(
    store: &ControlStore,
    (run_id, node_key): (Uuid, &str),
    status: &str,
) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_run_nodes SET status=$3 WHERE run_id=$1 AND node_key=$2",
        vec![
            Parameter::Id(run_id),
            Parameter::Text(node_key.to_owned()),
            Parameter::Text(status.to_owned()),
        ],
    )
    .await
    .expect("set the node status");
    commit(transaction).await.expect("commit");
}

/// Record an attached check of `run_id` that finished with `status`, as a worker's check result does.
pub(crate) async fn insert_check(
    store: &ControlStore,
    (run_id, node_key): (Uuid, &str),
    status: &str,
) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, kind) VALUES ($1,$2,$3,FALSE,'check')",
        vec![
            Parameter::Id(run_id),
            Parameter::Text(node_key.to_owned()),
            Parameter::Text(status.to_owned()),
        ],
    )
    .await
    .expect("record the check");
    commit(transaction).await.expect("commit");
}

/// How a refusal says the build goes beyond the runs it names, without the roles that grant it.
pub(crate) fn beyond_rerun(reason: &str) -> Option<&str> {
    reason
        .split_once("covers only a build of the runs it names, and ")
        .and_then(|(_, beyond)| beyond.split("; granted by roles: ").next())
}

/// Make `name` read `deps` in `input`, as a compiled model's `ref` calls do.
pub(crate) fn set_deps(input: &mut SnapshotInput, name: &str, deps: &[&str]) {
    input.nodes.get_mut(name).expect("node").definition["deps"] = json!(deps);
}

/// DuckShop's group version case: its jobs, its group, and the group once a version drops `marts_job`.
pub(crate) fn group_version_case() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration/group_version_skip.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("DuckShop group versions"))
        .expect("group version case")
}

/// A published `nightly_job_group` that stages customers with `staging_job` and then builds orders with `marts_job`, requested and started with `staging_job` built: the snapshot input it published, the group's run ID, the staging claim and the scheduler lease.
pub(crate) async fn group_after_staging(
    store: &ControlStore,
    location: Uuid,
    (pin_version, actor): (bool, &str),
) -> (SnapshotInput, Uuid, RunClaim, SchedulerLease) {
    let mut input = snapshot(location);
    input.nodes.get_mut("orders").expect("orders").definition["deps"] = json!(["customers"]);
    let case: Value = group_version_case();
    let mut groups: Value = case["groups"].clone();
    groups["nightly_job_group"]["pin_version"] = json!(pin_version);
    input.documents.insert("jobs".into(), case["jobs"].clone());
    input.documents.insert("groups".into(), groups);
    publish_snapshot(store, &input).await.expect("publish");
    let context = AuditContext {
        actor: actor.into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    let group: Uuid = Uuid::now_v7();
    request_job_run(
        store,
        (&context, None),
        &JobRunRequest {
            run_id: group,
            location_id: location,
            target: "development".into(),
            job_key: "nightly_job_group".into(),
            reason: "Build the nightly group".into(),
            priority: 0,
            window: None,
            full_refresh: false,
            select: Vec::new(),
            exclude: Vec::new(),
        },
    )
    .await
    .expect("request group");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let limits = BTreeMap::new();
    let scope = (location, "development");
    advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
        .await
        .expect("start group");
    let staging = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
        .await
        .expect("claim staging")
        .expect("staging ready");
    succeed(store, &staging).await;
    advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
        .await
        .expect("advance after staging");
    (input, group, staging, lease)
}

/// Who starts a test group run: a person holding `role` everywhere, named as a signed-in session names them, or the test operator, who is no person.
pub(crate) async fn group_actor(
    store: &ControlStore,
    (context, admin): (&AuditContext, Uuid),
    role: Option<BuiltinRole>,
) -> String {
    let Some(role) = role else {
        return "test-operator".into();
    };
    let person = person_with(store, (context, admin), "orders-starter", &[role]).await;
    format!("principal:{person}")
}

/// Publishes `input` again as `generation`, with customers' SQL changed.
pub(crate) async fn republish_customers(
    store: &ControlStore,
    input: &mut SnapshotInput,
    generation: i64,
) {
    input.generation = generation;
    let customers = input.nodes.get_mut("customers").expect("customers");
    customers.raw_sql = Some(format!("select {generation} as id"));
    customers.compiled_sql = Some(format!("select {generation} as id"));
    publish_snapshot(store, input).await.expect("republish");
}

/// The orders snapshot with one job per `(job, node, upstream jobs)`, a node it lacks added as a model like orders, in a group whose downstream members skip when an upstream one fails.
pub(crate) fn group_snapshot(location: Uuid, members: &[(&str, &str, &[&str])]) -> SnapshotInput {
    let mut input = snapshot(location);
    let node_of: BTreeMap<&str, &str> =
        members.iter().map(|(job, node, _)| (*job, *node)).collect();
    let model: SnapshotNode = input.nodes["orders"].clone();
    for (_, node, upstream) in members {
        let deps: BTreeSet<&str> = upstream.iter().map(|job| node_of[job]).collect();
        input
            .nodes
            .entry((*node).to_owned())
            .or_insert_with(|| model.clone())
            .definition["deps"] = json!(deps);
    }
    let jobs: serde_json::Map<String, serde_json::Value> = members
        .iter()
        .map(|(job, node, _)| {
            (
                (*job).into(),
                json!({"description": job, "selection": [node]}),
            )
        })
        .collect();
    let waits: serde_json::Map<String, serde_json::Value> = members
        .iter()
        .map(|(job, _, upstream)| ((*job).into(), json!(upstream)))
        .collect();
    let skip: serde_json::Map<String, serde_json::Value> = members
        .iter()
        .filter(|(_, _, upstream)| !upstream.is_empty())
        .map(|(job, _, _)| ((*job).into(), json!("skip")))
        .collect();
    let selection: BTreeSet<&str> = members.iter().map(|(_, node, _)| *node).collect();
    input.documents.insert("jobs".into(), json!(jobs));
    input.documents.insert(
        "groups".into(),
        json!({"nightly_job_group": {
            "description": "Nightly", "selection": selection, "jobs": waits, "dependency_failure": skip
        }}),
    );
    input
}

/// A request of `kind` for `job`, with its own `warehouse` setting when `own` names one.
pub(crate) fn warehouse_request(kind: RunKind, job: Option<&str>, own: Option<&str>) -> RunRequest {
    let run_id = Uuid::now_v7();
    let settings: BTreeMap<String, Value> = own
        .map(|warehouse| ("warehouse".to_owned(), json!(warehouse)))
        .into_iter()
        .collect();
    serde_json::from_value(json!({
        "run_id": run_id, "location_id": Uuid::now_v7(), "target": "production", "snapshot_id": Uuid::now_v7(),
        "image_id": null, "kind": kind, "origin": "manual", "job_key": job, "parent_run_id": null,
        "root_run_id": run_id, "trigger_id": null, "tick_id": null, "rerun_of_run_id": null,
        "requested_by": "test-operator", "priority": 0, "selection": [], "write_set": [], "settings": settings,
    }))
    .expect("run request")
}

/// A Snowflake connection document whose `build` warehouse comes from `SNOWFLAKE_WAREHOUSE`.
pub(crate) fn connection_document(build: &str) -> Value {
    json!({
        "adapter": "snowflake", "account": null, "host": null, "user": null, "role": null, "warehouse": build,
        "database": null, "auth_method": null,
        "warehouses": [{ "group": "build", "job": null, "warehouse": build, "origin": "connection", "setting": "warehouse", "environment": ["SNOWFLAKE_WAREHOUSE"] }],
        "names": { "large": "LARGE_WH" },
    })
}

/// [`connection_document`] as the connection a version published.
pub(crate) fn published_connection(build: &str) -> ConnectionDetails {
    serde_json::from_value(connection_document(build)).expect("connection")
}

/// One listing of the development target, in its own read.
pub(crate) async fn listed(
    store: &ControlStore,
    location: Uuid,
    listing: RunsListing,
) -> RunListing {
    let transaction = begin(store, TransactionMode::Read).await.expect("read");
    let (transaction, (runs, unreadable)) =
        list_runs_in::<SqlRunHost>(transaction, (location, "development"), listing)
            .await
            .expect("listing");
    commit(transaction).await.expect("commit");
    RunListing { runs, unreadable }
}

/// The run numbers listed and the run numbers marked unreadable.
pub(crate) fn run_numbers(listing: &RunListing) -> (Vec<u128>, Vec<u128>) {
    (
        listing
            .runs
            .iter()
            .map(|run| run.run_id.as_u128())
            .collect(),
        listing
            .unreadable
            .iter()
            .map(|run| run.run_id.as_u128())
            .collect(),
    )
}

/// A published `daily` group of three loads, from DuckShop's `group_unreadable_member` case, with `dependency_failure` as its members' policies (customers reads orders), queued and admitted: its location, snapshot and the scheduler's lease.
pub(crate) async fn started_daily_group(
    store: &ControlStore,
    dependency_failure: Value,
) -> (Uuid, Uuid, SchedulerLease) {
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let mut input = snapshot(location);
    input
        .nodes
        .get_mut("customers")
        .expect("customers")
        .definition["deps"] = json!(["orders"]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/duckshop/edge_cases/orchestration/group_unreadable_member.json");
    let case: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("DuckShop group"))
        .expect("group case");
    input.documents.insert("jobs".into(), case["jobs"].clone());
    let mut groups = case["groups"].clone();
    groups["daily"]["dependency_failure"] = dependency_failure;
    input.documents.insert("groups".into(), groups);
    let published = publish_snapshot(store, &input).await.expect("publish");
    let actor = AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    request_job_run(
        store,
        (&actor, None),
        &JobRunRequest {
            run_id: Uuid::now_v7(),
            location_id: location,
            target: "development".into(),
            job_key: "daily".into(),
            reason: "Load the warehouse once".into(),
            priority: 1,
            window: None,
            full_refresh: false,
            select: Vec::new(),
            exclude: Vec::new(),
        },
    )
    .await
    .expect("queue group");
    let lease = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    advance_groups::<SqlRunHost>(
        store,
        &lease,
        (&BTreeMap::new(), Some((location, "development"))),
    )
    .await
    .expect("admit group");
    (location, published.snapshot_id, lease)
}

/// Replace the stored request of the group member running `job` with one no release reads.
pub(crate) async fn make_unreadable(store: &ControlStore, job: &str) {
    let transaction = begin(store, TransactionMode::Write).await.expect("begin");
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET request_json='{}' WHERE job_key=$1 AND parent_run_id IS NOT NULL",
        vec![Parameter::Text(job.into())],
    )
    .await
    .expect("store a request no release reads");
    commit(transaction).await.expect("commit");
}

/// What a fake worker for `execution` decides as the real worker's build does, through core's execution graph over the snapshot's nodes and edges, seeded with how the upstream members' nodes ended: the nodes it skips, each with its root, and those the seeds hold back, as it reports them.
pub(crate) async fn core_decision(
    store: &ControlStore,
    execution: &crate::runs::models::RunExecution,
) -> (
    BTreeMap<String, String>,
    Vec<dagnet_server::group_outcomes::models::HeldBackNode>,
) {
    use dagnet_engine::execution_graph::main::execution_graph::execution_graph;
    use dagnet_engine::execution_graph::models::Outcomes;

    use dagnet_server::group_outcomes::main::held_back::held_back;

    let request = &execution.claim.request;
    let nodes =
        crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes(store, request.snapshot_id)
            .await
            .expect("snapshot nodes");
    let mut keys: Vec<String> = nodes.keys().cloned().collect();
    let mut edges: Vec<(String, String)> = Vec::new();
    for (key, node) in nodes.iter() {
        for dep in node.definition["deps"].as_array().into_iter().flatten() {
            edges.push((dep.as_str().unwrap_or_default().to_owned(), key.clone()));
        }
    }
    for seed in &execution.upstream_outcomes {
        keys.push(seed.node_key.clone());
        keys.extend(seed.root.as_ref().map(|root| root.node_key.clone()));
    }
    let graph = execution_graph(keys, edges, (Vec::new(), Vec::new()), Vec::new());
    let (_, held_back) = held_back(
        &graph,
        Outcomes::for_graph(&graph),
        execution
            .upstream_outcomes
            .iter()
            .filter(|seed| !request.selection.contains(&seed.node_key)),
        request.selection.iter().map(String::as_str),
    );
    let skips = held_back
        .iter()
        .map(|held| (held.node_key.clone(), held.root.node_key.clone()))
        .collect();
    (skips, held_back)
}

/// The nodes a fake worker for `execution` skips, each with its root, as `core_decision` decides them.
pub(crate) async fn core_skips(
    store: &ControlStore,
    execution: &crate::runs::models::RunExecution,
) -> BTreeMap<String, String> {
    core_decision(store, execution).await.0
}

/// A run of the customers job, as `request` freezes one, with the job's settings, job concurrency limit and narrowing.
pub(crate) fn customers_job_run(place: (Uuid, Uuid), id: u128) -> RunRequest {
    let mut past = request(place, id, 0, &["source:shop.customers", "model:customers"]);
    past.kind = RunKind::Job;
    past.job_key = Some("customers_job".into());
    past.settings = BTreeMap::from([("warehouse".into(), json!("ORDERS_WH"))]);
    past.job_concurrency_limits =
        BTreeMap::from([("warehouse_slots".into(), job_concurrency_slots(1, 4))]);
    past.narrowing = Some(crate::runs::models::RunNarrowing {
        select: vec!["customers+".into()],
        exclude: Vec::new(),
    });
    past
}

/// What a rerun of a [`customers_job_run`] records: that job, its settings, job concurrency limit and narrowing, a rerun of `{source}` in the chain `{job_run}` started, building `selection`.
pub(crate) fn customers_job_rerun(selection: &[&str]) -> Value {
    json!({
        "kind": "job",
        "job_key": "customers_job",
        "origin": "rerun",
        "rerun_of": "{source}",
        "parent": null,
        "chain": "{job_run}",
        "settings": {"warehouse": "ORDERS_WH"},
        "job_concurrency_limits": {"warehouse_slots": {"amount": 1, "limit": 4}},
        "narrowing": {"select": ["customers+"], "exclude": []},
        "selection": selection,
    })
}

/// What an ad-hoc build started as `origin` records: no job, no link and nothing of a job's settings, building `selection`.
pub(crate) fn adhoc_build(origin: &str, selection: &[&str]) -> Value {
    json!({
        "kind": "adhoc",
        "job_key": null,
        "origin": origin,
        "rerun_of": null,
        "parent": null,
        "chain": null,
        "settings": {},
        "job_concurrency_limits": {},
        "narrowing": null,
        "selection": selection,
    })
}

/// `expected` with each placeholder, such as `{source}`, replaced by its run's ID.
pub(crate) fn with_run_ids(expected: &Value, ids: &[(&str, Uuid)]) -> Value {
    let text = ids
        .iter()
        .fold(expected.to_string(), |text, (placeholder, id)| {
            text.replace(placeholder, &id.to_string())
        });
    serde_json::from_str(&text).expect("the expected record with run IDs")
}

/// What a launched run records about its job and its source, from its run row and frozen request.
pub(crate) async fn recorded(store: &ControlStore, run_id: Uuid) -> Value {
    let row = rows(
        store,
        "SELECT kind, job_key, origin, rerun_of_run_id, parent_run_id, request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await
    .into_iter()
    .next()
    .expect("the launched run");
    let frozen = json_column(&row["request_json"]);
    json!({
        "kind": row["kind"],
        "job_key": row["job_key"],
        "origin": row["origin"],
        "rerun_of": row["rerun_of_run_id"],
        "parent": row["parent_run_id"],
        "chain": frozen.get("chain_run_id").cloned().unwrap_or(Value::Null),
        "settings": frozen["settings"],
        "job_concurrency_limits": frozen.get("job_concurrency_limits").cloned().unwrap_or_else(|| json!({})),
        "narrowing": frozen.get("narrowing").cloned().unwrap_or(Value::Null),
        "selection": frozen["selection"],
    })
}

/// On a fresh `backend` store, `retries` retries of the job `orders` wait in its queue for their delay, then its schedule's first tick falls due: the rows that tick's statements returned, and whether it requested a new run rather than covering a waiting one.
pub(crate) async fn trigger_rows_read(
    backend: crate::control_store::tests::store_test_types::Backend,
    retries: usize,
) -> (usize, bool) {
    let fixture = crate::control_store::tests::store_helpers::open_test_store(backend)
        .await
        .expect("required backend");
    let store = &fixture.store;
    crate::store_migrations::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let location = crate::authorization::tests::location_helpers::create_location(
        store,
        "orders",
        "test-admin",
    )
    .await
    .expect("location");
    let mut input = snapshot(location);
    input.documents.insert(
        "jobs".into(),
        json!({"orders": {"description": "Build orders", "selection": ["orders"]}}),
    );
    let first = crate::scheduler::tests::contracts::ticks::helpers::calendar_text(0);
    input.documents.insert("triggers".into(), json!({"daily_orders": {"description": "Refresh orders", "job_key": "orders", "starts_at": first,
        "schedule": {"kind": "calendar", "times": [first], "refresh_at": "2030-01-01T00:00:00Z"}}}));
    let published =
        crate::snapshots::main::publication::publish_snapshot::publish_snapshot(store, &input)
            .await
            .expect("publish");
    for index in 0..retries {
        let mut retry = request(
            (location, published.snapshot_id),
            index as u128 + 1,
            0,
            &["orders"],
        );
        retry.kind = RunKind::Job;
        retry.job_key = Some("orders".into());
        retry.retry = Some(dagnet_server::runs::models::RunRetry {
            attempt: 1,
            not_before: chrono::Utc::now() + chrono::TimeDelta::hours(1),
        });
        queue(store, &retry).await;
    }
    crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes(store, published.snapshot_id)
        .await
        .expect("decode the snapshot once, as the publication's background decode would");
    let trigger = dagnet_server::declarations::main::list_triggers::list_triggers::<
        crate::declarations::models::TriggerRecord,
    >(store, location, "development")
    .await
    .expect("trigger")[0]
        .trigger_id;
    let lease =
        crate::scheduler::tests::contracts::helpers::acquire_lease(store, (Uuid::now_v7(), None))
            .await
            .expect("elect")
            .expect("leader");
    let (plan, rows) = dagnet_store::store::testing::ROWS
        .scope(std::cell::Cell::new(0), async {
            let plan = crate::scheduler::tests::contracts::helpers::evaluate_trigger(
                store, &lease, trigger,
            )
            .await
            .expect("tick")
            .expect("active trigger");
            (
                plan,
                dagnet_store::store::testing::ROWS.with(std::cell::Cell::get),
            )
        })
        .await;
    crate::control_store::tests::store_helpers::close_test_store(fixture).await;
    let requested = matches!(
        plan.actions[0].decision,
        dagnet_control::scheduler::models::TickDecision::Requested { .. }
    );
    (rows, requested)
}

/// On a fresh SQLite store, `history` finished runs of one target, each with a worker log, ended an hour apart, whose logs are pruned to the newest 25: the VM steps of the costliest writer turn pruning them to the newest 20, and the logs it pruned.
pub(crate) async fn log_pruning_turn_steps(history: i64) -> (u64, usize) {
    let fixture = crate::control_store::tests::store_helpers::open_test_store(
        crate::control_store::tests::store_test_types::Backend::Sqlite,
    )
    .await
    .expect("store");
    let store = &fixture.store;
    crate::store_migrations::main::migrate_store::migrate_store(store)
        .await
        .expect("migrate");
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let published = publish_snapshot(store, &snapshot(location))
        .await
        .expect("publish");
    let hours: Vec<Value> = (0..history).map(|index| json!(history - index)).collect();
    seed_logged_runs(store, (location, published.snapshot_id), &hours).await;
    let keep = |count: u16| RunLogRetention::new(365, count).expect("retention");
    prune_run_logs(store, keep(25))
        .await
        .expect("first pruning");
    let (pruned, (_, steps)) =
        crate::control_store::tests::store_helpers::costliest_writer_turn(async {
            prune_run_logs(store, keep(20))
                .await
                .expect("second pruning")
        })
        .await;
    crate::control_store::tests::store_helpers::close_test_store(fixture).await;
    (steps, pruned)
}

/// Selections evaluated by the planner that selects exactly the keys it is given.
pub(crate) fn exact_key_selection() -> &'static crate::runs::models::PlannerSelection {
    static SELECTION: std::sync::LazyLock<crate::runs::models::PlannerSelection> =
        std::sync::LazyLock::new(|| {
            crate::runs::models::PlannerSelection(std::sync::Arc::new(
                crate::runs::tests::test_types::ExactKeyPlanner,
            ))
        });
    &SELECTION
}

/// When the listing that read the run that ended at `ended_at` in the slice before its own reported, on the day `days_back` days ago, for a store keeping `retention_days`: a minute into the 300-second listing after the one whose share of that day's run ends, from the retention start at midnight to the next midnight in 288 equal parts, holds the run.
pub(crate) fn slice_report_at(
    ended_at: chrono::DateTime<chrono::Utc>,
    retention_days: i64,
    days_back: i64,
) -> chrono::DateTime<chrono::Utc> {
    let day = (chrono::Utc::now() - chrono::TimeDelta::days(days_back))
        .date_naive()
        .and_time(chrono::NaiveTime::MIN)
        .and_utc();
    let retention = chrono::TimeDelta::days(retention_days);
    let part = (retention + chrono::TimeDelta::days(1)).num_milliseconds() / 288;
    let share = (ended_at - (day - retention)).num_milliseconds() / part;
    day + chrono::TimeDelta::seconds(300 * (share + 1) + 60)
}
