//! Real slot accounting and successful completion through the public worker lifecycle.

use crate::runs::models::SqlRunHost;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::lease_helpers::extend_lease_through_test;
use crate::run_output::models::{RecallBatch, RecallRecord};
use crate::runs::main::execution::publish_run_recall::publish_run_recall;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::JobRunRequest;
use crate::runs::models::RunRequest;
use crate::runs::models::{RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::helpers::group_snapshot;
use crate::runs::tests::helpers::snapshot;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOrigin;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::models::{ControlStore, Parameter};
use dagnet_store::store::testing::STATEMENTS;
use serde_json::json;
use sqlbuild_recall::records::models::RecallValue;
use sqlbuild_recall::schema::models::Table;
use uuid::Uuid;

/// Each write-claimed node's holder, by run number.
pub(crate) async fn holders(store: &ControlStore) -> BTreeMap<String, u128> {
    claim_rows(store, "SELECT node_key, run_id FROM sqb_write_claims")
        .await
        .into_iter()
        .collect()
}

/// Each node's waiting runs, by run number, in the order they were claimed.
pub(crate) async fn waiters(store: &ControlStore) -> BTreeMap<String, Vec<u128>> {
    let mut waiting: BTreeMap<String, Vec<u128>> = BTreeMap::new();
    for (node, run) in claim_rows(
        store,
        "SELECT node_key, run_id FROM sqb_write_claim_waits ORDER BY claimed_storage_id",
    )
    .await
    {
        waiting.entry(node).or_default().push(run);
    }
    waiting
}

async fn claim_rows(store: &ControlStore, sql: &str) -> Vec<(String, u128)> {
    crate::runs::tests::helpers::rows(store, sql, vec![])
        .await
        .into_iter()
        .map(|row| {
            (
                row["node_key"].as_str().expect("node").to_owned(),
                Uuid::parse_str(row["run_id"].as_str().expect("run"))
                    .expect("run ID")
                    .as_u128(),
            )
        })
        .collect()
}

pub(crate) async fn slot_counts(store: &ControlStore) -> BTreeMap<String, i64> {
    let sql = "SELECT group_key, count(*) FROM sqb_concurrency_slots GROUP BY group_key";
    let ControlStore::Postgres(dagnet_store::store::models::PostgresStore { pool, .. }) = store
    else {
        let ControlStore::Sqlite(path) = store else {
            unreachable!()
        };
        return rusqlite::Connection::open(path)
            .expect("inspect SQLite")
            .prepare(sql)
            .expect("slot query")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("SQLite slot counts")
            .map(|row| row.map(by_group))
            .collect::<Result<_, _>>()
            .expect("decode slot counts");
    };
    sqlx_core::query_as::query_as::<_, (String, i64)>(sql)
        .fetch_all(pool)
        .await
        .expect("PostgreSQL slot counts")
        .into_iter()
        .map(by_group)
        .collect()
}

/// Slot keys carry their location and target; tests count by group name.
fn by_group((key, count): (String, i64)) -> (String, i64) {
    (
        key.rsplit_once('/')
            .map_or(key.as_str(), |(_, group)| group)
            .to_owned(),
        count,
    )
}

pub(crate) async fn succeed(store: &ControlStore, claim: &RunClaim) {
    finish(store, claim, (NodeOutcome::Success, RunOutcome::Success)).await;
}

/// Every selected node and the run succeed, the run having let `ignored` audit failures through.
pub(crate) async fn succeed_ignoring_audit_failures(
    store: &ControlStore,
    claim: &RunClaim,
    ignored: u32,
) {
    finish_reporting(
        store,
        claim,
        (NodeOutcome::Success, RunOutcome::Success),
        vec![RunChange::AuditFailuresIgnored { count: ignored }],
    )
    .await;
}

/// The claimed worker records one `audit_completed` result per `(audit, ignored)` on the claim's `orders` model.
pub(crate) async fn publish_audit_results(
    store: &ControlStore,
    claim: &RunClaim,
    audits: &[(String, bool)],
) {
    let records = audits
        .iter()
        .enumerate()
        .map(|(index, (audit, ignored))| {
            let severity = ["warn", "error"][usize::from(*ignored)];
            let payload = json!({"audit_name": audit, "audit_definition_name": "not_null",
                "evaluation_mode": "violations", "outcome": severity, "severity": severity,
                "run_scope_phase": "model", "attachment_kind": "column", "attached_target_kind": "model",
                "attached_target_name": "orders", "attached_column_name": "order_id",
                "binding_key": format!("orders.{audit}"), "violation_count": index + 2,
                "executed_sql": "select 1", "ignored": ignored});
            RecallRecord {
                table: Table::Events,
                values: BTreeMap::from([
                    ("event_id".into(), RecallValue::Text(format!("audit-{audit}"))),
                    ("event_type".into(), RecallValue::Text("audit_completed".into())),
                    ("event_schema_version".into(), RecallValue::Integer(1)),
                    ("event_kind".into(), RecallValue::Text("lifecycle".into())),
                    ("severity".into(), RecallValue::Text("info".into())),
                    (
                        "occurred_at".into(),
                        RecallValue::Text(format!("2026-01-01T00:00:{index:02}Z")),
                    ),
                    ("producer".into(), RecallValue::Text("sqb".into())),
                    ("run_id".into(), RecallValue::Text("sqb-run".into())),
                    (
                        "invocation_sequence".into(),
                        RecallValue::Integer(i64::try_from(index).expect("small index")),
                    ),
                    ("payload".into(), RecallValue::Text(payload.to_string())),
                ]),
            }
        })
        .collect();
    publish_run_recall(
        store,
        (claim.request.run_id, claim.claim_id),
        &RecallBatch {
            invocation_id: "execution".into(),
            records,
        },
    )
    .await
    .expect("publish audit results");
}

/// Every selected node and the run end with the given outcomes.
pub(crate) async fn finish(
    store: &ControlStore,
    claim: &RunClaim,
    outcomes: (NodeOutcome, RunOutcome),
) {
    finish_reporting(store, claim, outcomes, Vec::new()).await;
}

/// `finish`, publishing `reported` after the nodes and before the run finishes.
async fn finish_reporting(
    store: &ControlStore,
    claim: &RunClaim,
    (node_outcome, run_outcome): (NodeOutcome, RunOutcome),
    reported: Vec<RunChange>,
) {
    let mut changes = vec![RunChange::Started];
    changes.extend(
        claim
            .request
            .selection
            .iter()
            .map(|node| RunChange::NodeFinished {
                node_key: node.clone(),
                outcome: node_outcome,
                rows_affected: Some(1),
                table_rows: None,
                no_change_reason: None,
                error_code: None,
                skipped_because_of: None,
                error_message: None,
                phase: None,
                action: None,
                warnings: Vec::new(),
                soft_skip: false,
            }),
    );
    changes.extend(reported);
    changes.push(RunChange::Finished {
        outcome: run_outcome,
        reason: "synthetic child completed".into(),
        reason_code: None,
        exit_code: Some(0),
        help: None,
    });
    for change in changes {
        change_run::<SqlRunHost>(
            store,
            RunAuthority::RunProcess {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            },
            &RunChangeRequest {
                event_id: Uuid::now_v7(),
                run_id: claim.request.run_id,
                claim_id: Some(claim.claim_id),
                change,
            },
        )
        .await
        .expect("worker fact");
    }
}

/// Claim `count` runs with `caps`, each of which must be claimable, then refuse one more.
pub(crate) async fn claim_exactly(
    store: &ControlStore,
    lease: &SchedulerLease,
    (caps, count): (&BTreeMap<String, NonZeroU32>, usize),
) -> Vec<RunClaim> {
    let mut claims: Vec<RunClaim> = Vec::new();
    for _ in 0..count {
        claims.push(
            claim_next_run::<SqlRunHost>(store, lease, caps, None)
                .await
                .expect("claim")
                .expect("claimable within the limit"),
        );
    }
    assert!(
        claim_next_run::<SqlRunHost>(store, lease, caps, None)
            .await
            .expect("claim")
            .is_none(),
        "no run past the limit is claimable"
    );
    claims
}

/// Publish the orders location's nightly group: staging, then marts and inventory reading customers.
pub(crate) async fn publish_dependency_group(
    store: &ControlStore,
    location: uuid::Uuid,
    policies: (&serde_json::Value, &serde_json::Value),
) {
    publish_snapshot(store, &dependency_group_input(location, policies))
        .await
        .expect("publish");
}

/// The dependency group's snapshot: staging_job, then marts_job and inventory_job reading its node.
fn dependency_group_input(
    location: uuid::Uuid,
    (dependency_failure, failed_config): (&serde_json::Value, &serde_json::Value),
) -> crate::snapshots::models::SnapshotInput {
    let mut input = crate::runs::tests::helpers::snapshot(location);
    input
        .nodes
        .get_mut("customers")
        .expect("customers node")
        .definition["config"] = failed_config.clone();
    for node in ["orders", "inventory"] {
        input.nodes.get_mut(node).expect("node").definition["deps"] =
            serde_json::json!(["customers"]);
    }
    input.documents.insert(
        "jobs".into(),
        serde_json::json!({
            "staging_job": {"description": "Stage customers", "selection": ["customers"]},
            "marts_job": {"description": "Build orders", "selection": ["orders"]},
            "inventory_job": {"description": "Build inventory", "selection": ["inventory"]}
        }),
    );
    input.documents.insert("groups".into(), serde_json::json!({"nightly_job_group": {
        "description": "Stage, then build orders and inventory",
        "selection": ["customers", "inventory", "orders"],
        "jobs": {"staging_job": [], "marts_job": ["staging_job"], "inventory_job": ["staging_job"]},
        "dependency_failure": dependency_failure
    }}));
    input
}

/// Publish the dependency group, scheduled daily, with marts_job running regardless of failures and `member` given `value` as its `setting`, such as a time of day as `start_by` or `not_before`.
pub(crate) async fn publish_group_setting(
    store: &ControlStore,
    location: uuid::Uuid,
    (setting, member, value): (&str, &str, &serde_json::Value),
) -> Result<(), dagnet_store::store::errors::ControlError> {
    let mut input = dependency_group_input(
        location,
        (
            &serde_json::json!({"marts_job": "run"}),
            &serde_json::json!({}),
        ),
    );
    input.documents.get_mut("groups").expect("groups")["nightly_job_group"][setting] =
        serde_json::json!({member: value});
    input.documents.insert(
        "triggers".into(),
        serde_json::json!({"nightly": {"description": "Build nightly", "job_key": "nightly_job_group",
            "schedule": {"kind": "cron", "expression": "0 6 * * *", "timezone": "UTC"}, "default_status": "paused"}}),
    );
    publish_snapshot(store, &input).await.map(|_| ())
}

/// Queue the nightly group run as `origin` started it, due `due_minutes_ago` (a schedule's run with its tick), rerun once when `rerun` is set (`true` for its automatic retry, `false` for a person's rerun), and return the run whose members are claimed.
pub(crate) async fn queue_start_by_group(
    store: &ControlStore,
    location: Uuid,
    (origin, due_minutes_ago, rerun): (RunOrigin, i64, Option<bool>),
) -> Uuid {
    let context = dagnet_auth::credentials::models::AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    let first = Uuid::now_v7();
    crate::runs::main::requests::request_job_run::request_job_run(
        store,
        (&context, None),
        &crate::runs::models::JobRunRequest {
            run_id: first,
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
    let trigger = dagnet_server::declarations::main::list_triggers::list_triggers::<
        crate::declarations::models::TriggerRecord,
    >(store, location, "development")
    .await
    .expect("triggers")[0]
        .trigger_id;
    dagnet_store::store::main::write::write(store, |transaction| async move {
        let due = transaction.now - chrono::TimeDelta::minutes(due_minutes_ago);
        let (mut transaction, rows) = dagnet_store::store::main::query::query(
            transaction,
            "SELECT request_json FROM sqb_runs WHERE run_id=$1",
            vec![Parameter::Id(first)],
        )
        .await?;
        let mut request: RunRequest =
            serde_json::from_value(rows[0]["request_json"].clone()).expect("request");
        request.origin = origin;
        request.trigger_id = (origin != RunOrigin::Manual).then_some(trigger);
        request.tick_id = (origin == RunOrigin::Schedule).then_some(Uuid::now_v7());
        for tick in request.tick_id.into_iter() {
            (transaction, _) = dagnet_store::store::main::query::query(
                transaction,
                "INSERT INTO sqb_ticks (tick_id, trigger_id, scheduled_for, evaluated_at, epoch, outcome, run_id) \
                 VALUES ($1,$2,$3,$3,1,'requested',$4)",
                vec![Parameter::Id(tick), Parameter::Id(trigger), Parameter::Time(due), Parameter::Id(first)],
            )
            .await?;
        }
        (transaction, _) = dagnet_store::store::main::query::query(
            transaction,
            "UPDATE sqb_runs SET origin=$1, trigger_id=$2, tick_id=$3, queued_at=$4, request_json=$5 WHERE run_id=$6",
            vec![
                Parameter::Text(origin.as_str().into()),
                Parameter::OptionalId(request.trigger_id),
                Parameter::OptionalId(request.tick_id),
                Parameter::Time(due),
                Parameter::Json(serde_json::to_value(&request).expect("json")),
                Parameter::Id(first),
            ],
        )
        .await?;
        let mut claimed = first;
        for automatic in rerun.into_iter() {
            let now = transaction.now;
            (transaction, _) = dagnet_store::store::main::query::query(
                transaction,
                "UPDATE sqb_runs SET status='failed', ended_at=$1 WHERE run_id=$2 OR parent_run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(first)],
            )
            .await?;
            claimed = Uuid::now_v7();
            let again = RunRequest {
                run_id: claimed,
                root_run_id: claimed,
                origin: RunOrigin::Rerun,
                trigger_id: None,
                tick_id: None,
                rerun_of_run_id: Some(first),
                chain_run_id: Some(first),
                retry: automatic.then_some(dagnet_server::runs::models::RunRetry {
                    attempt: 1,
                    not_before: now,
                }),
                ..request.clone()
            };
            transaction =
                crate::runs::main::requests::queue_run::queue_run(transaction, &again).await?;
        }
        Ok((transaction, claimed))
    })
    .await
    .expect("start the group run")
}

/// Retry marts_job in the started group run `group` once per entry of `member_rerun`, each after failing the attempt before it: `true` for an automatic retry, `false` for a person's.
pub(crate) async fn rerun_start_by_member(
    store: &ControlStore,
    group: Uuid,
    member_rerun: &'static [bool],
) {
    dagnet_store::store::main::write::write(store, |transaction| async move {
        let (mut transaction, rows) = dagnet_store::store::main::query::query(
            transaction,
            "SELECT request_json FROM sqb_runs WHERE parent_run_id=$1 AND job_key='marts_job'",
            vec![Parameter::Id(group)],
        )
        .await?;
        let mut latest: RunRequest =
            serde_json::from_value(rows[0]["request_json"].clone()).expect("member");
        for (attempt, automatic) in (2u8..).zip(member_rerun.iter().copied()) {
            let now = transaction.now;
            (transaction, _) = dagnet_store::store::main::query::query(
                transaction,
                "UPDATE sqb_runs SET status='failed', ended_at=$1 WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(latest.run_id)],
            )
            .await?;
            let again = RunRequest {
                run_id: Uuid::now_v7(),
                origin: RunOrigin::Rerun,
                rerun_of_run_id: Some(latest.run_id),
                chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
                retry: automatic.then_some(dagnet_server::runs::models::RunRetry {
                    attempt: 1,
                    not_before: now,
                }),
                member_attempt: Some(attempt),
                ..latest.clone()
            };
            transaction =
                crate::runs::main::requests::queue_run::queue_run(transaction, &again).await?;
            latest = again;
        }
        Ok((transaction, ()))
    })
    .await
    .expect("retry marts_job");
}

/// Run each dependent the failed staging job left runnable, then read the ones the group ended.
pub(crate) async fn member_reactions(
    store: &ControlStore,
    lease: &dagnet_control::scheduler::models::SchedulerLease,
    (limits, scope): (
        &std::collections::BTreeMap<String, std::num::NonZeroU32>,
        (uuid::Uuid, &str),
    ),
) -> std::collections::BTreeMap<String, crate::runs::tests::test_types::MemberReaction> {
    use crate::runs::tests::test_types::MemberReaction;
    let mut reactions = std::collections::BTreeMap::new();
    for _ in 0..2 {
        let Some(claim) = dagnet_server::runs::main::execution::claim_next_run::claim_next_run::<
            crate::runs::models::SqlRunHost,
        >(store, lease, limits, Some(scope))
        .await
        .expect("claim dependent") else {
            break;
        };
        let execution = crate::runs::main::execution::run_execution::run_execution(
            store,
            (claim.request.run_id, claim.claim_id),
            dagnet_server::lost_runs::models::StaleClaimTimeout::default(),
        )
        .await
        .expect("execution")
        .expect("claimed");
        let skips = crate::runs::tests::helpers::core_skips(store, &execution).await;
        let mut skipped: Vec<(&'static str, &'static str)> = skips
            .iter()
            .map(|(node, cause)| {
                (
                    ["orders", "inventory"]
                        .into_iter()
                        .find(|known| known == node)
                        .expect("known node"),
                    ["customers"]
                        .into_iter()
                        .find(|known| known == cause)
                        .unwrap_or("other"),
                )
            })
            .collect();
        skipped.sort_unstable();
        let outcome = [
            (NodeOutcome::Skipped, RunOutcome::Failed),
            (NodeOutcome::Success, RunOutcome::Success),
        ][usize::from(skipped.is_empty())];
        finish(store, &claim, outcome).await;
        reactions.insert(
            claim.request.job_key.clone().expect("member"),
            MemberReaction::Runs(skipped),
        );
    }
    let runs = crate::runs::main::listings::list_runs::list_runs(store, scope, 100)
        .await
        .expect("runs")
        .runs;
    let unclaimed: Vec<&str> = ["marts_job", "inventory_job"]
        .into_iter()
        .filter(|member| !reactions.contains_key(*member))
        .collect();
    for member in unclaimed {
        let record = runs
            .iter()
            .find(|record| record.job_key.as_deref() == Some(member))
            .expect("member run");
        assert_eq!(
            (record.status, record.launched_at),
            (dagnet_server::groups::models::RunStatus::Skipped, None),
            "{member} ends skipped without launching"
        );
        let nodes = crate::runs::tests::helpers::rows(
            store,
            "SELECT status, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node'",
            vec![dagnet_store::store::models::Parameter::Id(record.run_id)],
        )
        .await;
        assert!(
            nodes.iter().all(
                |node| node["status"] == "skipped" && node["skipped_because_of"] == "customers"
            ),
            "{member}: {nodes:?}"
        );
        reactions.insert(member.into(), MemberReaction::Skipped);
    }
    reactions
}

/// The lease, pool limits and `(location, target)` a test claims runs with.
type ClaimScope<'a> = (
    &'a SchedulerLease,
    (&'a BTreeMap<String, NonZeroU32>, (Uuid, &'a str)),
);

/// With a retry delay, nothing starts until the test moves the retry's `not_before` into the past.
pub(crate) async fn wait_out_retry_delay(
    store: &ControlStore,
    (lease, (limits, scope)): ClaimScope<'_>,
    (run_id, delay_seconds): (Uuid, u32),
    description: &str,
) {
    let 1.. = delay_seconds else {
        return;
    };
    assert!(
        claim_next_run::<SqlRunHost>(store, lease, limits, Some(scope))
            .await
            .expect("claim during the delay")
            .is_none(),
        "{description}: nothing starts while the member waits out its delay"
    );
    let stored = crate::runs::tests::helpers::rows(
        store,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![dagnet_store::store::models::Parameter::Id(run_id)],
    )
    .await
    .remove(0)["request_json"]
        .clone();
    let mut request = stored.as_str().map_or(stored.clone(), |text| {
        serde_json::from_str(text).expect("request")
    });
    request["retry"]["not_before"] = serde_json::json!("2000-01-01T00:00:00Z");
    let transaction = dagnet_store::store::main::begin::begin(
        store,
        dagnet_store::store::models::TransactionMode::Write,
    )
    .await
    .expect("begin");
    let (transaction, _) = dagnet_store::store::main::query::query(
        transaction,
        "UPDATE sqb_runs SET request_json=$1 WHERE run_id=$2",
        vec![
            dagnet_store::store::models::Parameter::Json(request),
            dagnet_store::store::models::Parameter::Id(run_id),
        ],
    )
    .await
    .expect("end the delay");
    dagnet_store::store::main::commit::commit(transaction)
        .await
        .expect("commit");
}

/// The claimed run's worker reports `change`.
pub(crate) async fn report(store: &ControlStore, claim: &RunClaim, change: RunChange) {
    change_run::<SqlRunHost>(
        store,
        RunAuthority::RunProcess {
            run_id: claim.request.run_id,
            claim_id: claim.claim_id,
        },
        &RunChangeRequest {
            event_id: Uuid::now_v7(),
            run_id: claim.request.run_id,
            claim_id: Some(claim.claim_id),
            change,
        },
    )
    .await
    .expect("worker fact");
}

/// A worker's report that `node_key` ended with `outcome`.
pub(crate) fn node_finished(node_key: &str, outcome: NodeOutcome) -> RunChange {
    RunChange::NodeFinished {
        node_key: node_key.into(),
        outcome,
        rows_affected: None,
        table_rows: None,
        no_change_reason: None,
        error_code: None,
        skipped_because_of: None,
        error_message: None,
        phase: None,
        action: None,
        warnings: Vec::new(),
        soft_skip: false,
    }
}

/// The named nodes as a set.
pub(crate) fn keys(nodes: &[&str]) -> BTreeSet<String> {
    nodes.iter().map(|node| (*node).to_owned()).collect()
}

/// Node holders by run number, keyed by owned node names.
pub(crate) fn owned(holders: &[(&str, u128)]) -> BTreeMap<String, u128> {
    holders
        .iter()
        .map(|(node, run)| ((*node).to_owned(), *run))
        .collect()
}

/// The store's holders and waiters, each run named by `names`.
pub(crate) async fn named_claims(
    store: &ControlStore,
    names: &BTreeMap<u128, &'static str>,
) -> (
    BTreeMap<String, &'static str>,
    BTreeMap<String, Vec<&'static str>>,
) {
    let held = holders(store)
        .await
        .into_iter()
        .map(|(node, run)| (node, names[&run]))
        .collect();
    let waiting = waiters(store)
        .await
        .into_iter()
        .map(|(node, runs)| (node, runs.iter().map(|run| names[run]).collect()))
        .collect();
    (held, waiting)
}

/// An expected stage in the shape `named_claims` returns.
pub(crate) fn stage(
    (held, waiting): crate::runs::tests::test_types::ClaimStage,
) -> (
    BTreeMap<String, &'static str>,
    BTreeMap<String, Vec<&'static str>>,
) {
    (
        held.iter()
            .map(|(node, run)| ((*node).to_owned(), *run))
            .collect(),
        waiting
            .iter()
            .map(|(node, runs)| ((*node).to_owned(), runs.to_vec()))
            .collect(),
    )
}

/// Publishes `target` of `location` on the local DuckDB `file`, returning its snapshot.
pub(crate) async fn publish_on_file(
    store: &ControlStore,
    (location, target, file): (Uuid, &str, &str),
) -> Uuid {
    let mut input = snapshot(location);
    input.target = target.into();
    input.documents.insert(
        "connection".into(),
        serde_json::json!({"adapter": "duckdb", "host": file, "auth_method": "none"}),
    );
    publish_snapshot(store, &input)
        .await
        .expect("snapshot")
        .snapshot_id
}

/// The next claim while `waiting` members of a running group run wait for the one member before them, which is running: whether it claimed a run, and the statements it issued.
pub(crate) async fn waiting_member_claim(store: &ControlStore, waiting: usize) -> (bool, usize) {
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let names: Vec<(String, String)> = (0..waiting)
        .map(|index| {
            (
                format!("member_{index:03}_job"),
                format!("member_{index:03}"),
            )
        })
        .collect();
    let mut members: Vec<(&str, &str, &[&str])> = vec![("staging_job", "staging", &[])];
    members.extend(
        names
            .iter()
            .map(|(job, node)| (job.as_str(), node.as_str(), &["staging_job"][..])),
    );
    publish_snapshot(store, &group_snapshot(location, &members))
        .await
        .expect("publish");
    let context = AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    request_job_run(
        store,
        (&context, None),
        &JobRunRequest {
            run_id: Uuid::now_v7(),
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
    let elected = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let lease = extend_lease_through_test(store, elected).await;
    let limits = BTreeMap::new();
    let scope = (location, "development");
    advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
        .await
        .expect("start group");
    claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
        .await
        .expect("claim staging")
        .expect("staging ready");
    STATEMENTS
        .scope(Cell::new(0), async {
            let claimed = claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
                .await
                .expect("claim");
            (claimed.is_some(), STATEMENTS.with(Cell::get))
        })
        .await
}

/// The job of the run the next claim takes once the started group's `upstream_job`, behind a hundred waiting members, has a stored request no release reads, so that claim fails it; `downstream_job` runs after it whatever happens to it.
pub(crate) async fn claim_after_failing_upstream(store: &ControlStore) -> Option<String> {
    let location = create_location(store, "orders", "test-admin")
        .await
        .expect("location");
    let names: Vec<(String, String)> = (0..100)
        .map(|index| {
            (
                format!("member_{index:03}_job"),
                format!("member_{index:03}"),
            )
        })
        .collect();
    let mut members: Vec<(&str, &str, &[&str])> = vec![("staging_job", "staging", &[])];
    members.extend(
        names
            .iter()
            .map(|(job, node)| (job.as_str(), node.as_str(), &["staging_job"][..])),
    );
    members.push(("upstream_job", "upstream", &[]));
    members.push(("downstream_job", "downstream", &["upstream_job"]));
    let mut input = group_snapshot(location, &members);
    input.documents.get_mut("groups").expect("groups")["nightly_job_group"]["dependency_failure"]
        ["downstream_job"] = json!("run");
    publish_snapshot(store, &input).await.expect("publish");
    let context = AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    request_job_run(
        store,
        (&context, None),
        &JobRunRequest {
            run_id: Uuid::now_v7(),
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
    let elected = acquire_lease(store, (Uuid::now_v7(), None))
        .await
        .expect("elect")
        .expect("leader");
    let lease = extend_lease_through_test(store, elected).await;
    let limits = BTreeMap::new();
    let scope = (location, "development");
    advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
        .await
        .expect("start group");
    dagnet_store::store::main::write::write(store, |transaction| async move {
        let later = transaction.now + chrono::TimeDelta::minutes(1);
        let (transaction, _) = dagnet_store::store::main::query::query(
            transaction,
            "UPDATE sqb_runs SET queued_at=$1 WHERE parent_run_id IS NOT NULL AND job_key IN ('upstream_job', 'downstream_job')",
            vec![Parameter::Time(later)],
        )
        .await?;
        Ok((transaction, ()))
    })
    .await
    .expect("queue upstream_job and downstream_job behind the waiting members");
    claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
        .await
        .expect("claim staging")
        .expect("staging ready");
    crate::runs::tests::helpers::make_unreadable(store, "upstream_job").await;
    claim_next_run::<SqlRunHost>(store, &lease, &limits, Some(scope))
        .await
        .expect("claim")
        .and_then(|claim| claim.request.job_key)
}

/// `now` plus `minutes`, as the HH:MM a group setting takes.
pub(crate) fn clock(minutes: i64) -> String {
    (chrono::Utc::now() + chrono::TimeDelta::minutes(minutes))
        .format("%H:%M")
        .to_string()
}

/// The members of `group` the scheduler claims now, at most three, sorted.
pub(crate) async fn claim_members(
    store: &ControlStore,
    lease: &dagnet_control::scheduler::models::SchedulerLease,
    (location, group): (Uuid, Uuid),
) -> Vec<String> {
    let limits = BTreeMap::new();
    let mut claimed: Vec<String> = Vec::new();
    for _ in 0..3 {
        let Some(claim) =
            claim_next_run::<SqlRunHost>(store, lease, &limits, Some((location, "development")))
                .await
                .expect("claim a member")
        else {
            break;
        };
        assert_eq!(
            claim.request.parent_run_id,
            Some(group),
            "only this group run has members"
        );
        claimed.extend(claim.request.job_key.clone());
    }
    claimed.sort();
    claimed
}

/// The `not_before` waits of `job`'s queued run in the location's queue: each wait's time, zone and the minutes until it is due.
pub(crate) async fn queued_not_before(
    store: &ControlStore,
    location: Uuid,
    job: &str,
) -> Vec<(String, String, i64)> {
    let transaction = dagnet_store::store::main::begin::begin(
        store,
        dagnet_store::store::models::TransactionMode::Read,
    )
    .await
    .expect("begin");
    let (transaction, (queue, _)) =
        dagnet_server::runs::main::lifecycle::list_runs_in::list_runs_in::<SqlRunHost>(
            transaction,
            (location, "development"),
            dagnet_server::runs::types::RunsListing::Queue(10),
        )
        .await
        .expect("queue");
    dagnet_store::store::main::commit::commit(transaction)
        .await
        .expect("commit");
    let waits = queue
        .into_iter()
        .filter(|queued| queued.job_key.as_deref() == Some(job))
        .flat_map(|queued| queued.queue.map(|state| state.waits).unwrap_or_default());
    let mut found = Vec::new();
    for wait in waits {
        let dagnet_server::groups::models::QueueWait::NotBefore {
            time,
            timezone,
            due_at,
        } = wait
        else {
            panic!("{job} waits for something other than its time: {wait:?}");
        };
        found.push((time, timezone, (due_at - chrono::Utc::now()).num_minutes()));
    }
    found
}
