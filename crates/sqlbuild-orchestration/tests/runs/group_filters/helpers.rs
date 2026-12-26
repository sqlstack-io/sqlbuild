//! A job group of four jobs, A then B then C, and D on its own, with one node outside the group, run as a group's run filtered by node.

use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunRequest};
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::failure_event_helpers::fail_end_audit;
use crate::runs::tests::helpers::{json_column, rows, snapshot};
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::SnapshotInput;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, Parameter};

/// The group's job key.
pub(crate) const FILTER_GROUP: &str = "filter_job_group";

/// How each named job's run and nodes end.
pub(crate) type JobOutcomes<'a> = BTreeMap<&'a str, (NodeOutcome, RunOutcome)>;

/// Rounds of claiming and advancing that run every member of the group to its end.
const GROUP_ROUNDS: usize = 5;
/// The group's jobs: the most members one round can claim.
const GROUP_JOBS: usize = 4;

/// The group's singular audit, which reads job_c's customers and job_d's products.
pub(crate) const RECONCILE_AUDIT: &str = "audit:customers_match_products";

/// Publish the group, with `triggers` as the snapshot's triggers: job_a builds orders and order_items, job_b inventory, job_c customers and customer_notes, job_d products and product_prices; job_b waits for job_a, job_c for job_b, and job_c is skipped when a job it waits for fails. `refunds` reads orders and only report_job, outside the group, builds it.
pub(crate) async fn publish_filter_group(store: &ControlStore, location: Uuid, triggers: Value) {
    let input = filter_group_snapshot(location, triggers);
    publish_snapshot(store, &input).await.expect("publish");
}

/// [`publish_filter_group`] as version `generation`, with no triggers and [`RECONCILE_AUDIT`], DuckShop's singular audit that no job selects; each version describes product_prices differently.
pub(crate) async fn publish_audited_filter_group(
    store: &ControlStore,
    location: Uuid,
    generation: i64,
) -> Uuid {
    let mut input = filter_group_snapshot(location, json!({}));
    input.generation = generation;
    input
        .nodes
        .get_mut("product_prices")
        .expect("product_prices")
        .definition["description"] = json!(format!("Prices, version {generation}"));
    let case: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../benchmarks/duckshop/edge_cases/orchestration/group_audit_rerun.json"),
        )
        .expect("DuckShop group audit rerun case"),
    )
    .expect("synthetic audit");
    let mut audit = input.nodes["orders"].clone();
    audit.kind = "audit".into();
    audit.definition =
        json!({"name": case["audit"]["name"], "target": null, "deps": case["audit"]["reads"]});
    input.nodes.insert(RECONCILE_AUDIT.into(), audit);
    publish_snapshot(store, &input)
        .await
        .expect("publish")
        .snapshot_id
}

/// The first run of the location that claims once its groups advance: a member starting, on the version it starts on.
pub(crate) async fn claim_started(
    store: &ControlStore,
    (lease, location): (&SchedulerLease, Uuid),
) -> RunRequest {
    let limits = BTreeMap::new();
    let scope = (location, "development");
    for _ in 0..GROUP_ROUNDS {
        advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
            .await
            .expect("advance group");
        let claimed = claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
            .await
            .expect("claim");
        let Some(claim) = claimed else {
            continue;
        };
        return claim.request;
    }
    panic!("no run became claimable");
}

/// The snapshot [`publish_filter_group`] publishes.
fn filter_group_snapshot(location: Uuid, triggers: Value) -> SnapshotInput {
    let mut input = snapshot(location);
    let model = input.nodes["orders"].clone();
    for (key, deps) in [
        ("orders", json!([])),
        ("order_items", json!(["orders"])),
        ("inventory", json!(["orders"])),
        ("customers", json!(["inventory"])),
        ("customer_notes", json!(["customers"])),
        ("products", json!([])),
        ("product_prices", json!(["products"])),
        ("refunds", json!(["orders"])),
    ] {
        let mut node = model.clone();
        node.definition["deps"] = deps;
        input.nodes.insert(key.into(), node);
    }
    input.documents.insert(
        "jobs".into(),
        json!({
            "job_a": {"description": "Orders", "selection": ["order_items", "orders"]},
            "job_b": {"description": "Inventory", "selection": ["inventory"]},
            "job_c": {"description": "Customers", "selection": ["customer_notes", "customers"]},
            "job_d": {"description": "Products", "selection": ["product_prices", "products"]},
            "report_job": {"description": "Refunds, which test sensors start", "selection": ["refunds"]}
        }),
    );
    input.documents.insert(
        "groups".into(),
        json!({FILTER_GROUP: {
            "description": "Orders, then inventory, then customers; products on their own",
            "selection": ["customer_notes", "customers", "inventory", "order_items", "orders", "product_prices", "products"],
            "jobs": {"job_a": [], "job_b": ["job_a"], "job_c": ["job_b"], "job_d": []},
            "dependency_failure": {"job_c": "skip"}
        }}),
    );
    input.documents.insert("triggers".into(), triggers);
    input
}

/// Request run `run_id` of the group, filtered by `select` and `exclude` as the Plan page launches it.
pub(crate) async fn request_filtered_group(
    store: &ControlStore,
    (location, run_id): (Uuid, Uuid),
    (select, exclude): (&[&str], &[&str]),
) -> Result<bool, ControlError> {
    request_filtered_job(store, (location, run_id), FILTER_GROUP, (select, exclude)).await
}

/// Request run `run_id` of the job or group `job_key`, filtered by `select` and `exclude`.
pub(crate) async fn request_filtered_job(
    store: &ControlStore,
    (location, run_id): (Uuid, Uuid),
    job_key: &str,
    (select, exclude): (&[&str], &[&str]),
) -> Result<bool, ControlError> {
    let context = AuditContext {
        actor: "test-operator".into(),
        granting_role: "control-store-owner".into(),
        request_id: Uuid::now_v7(),
        ip_address: None,
    };
    let owned = |tokens: &[&str]| tokens.iter().map(|token| (*token).to_owned()).collect();
    request_job_run(
        store,
        (&context, Some(&ExactKeyPlanner)),
        &JobRunRequest {
            run_id,
            location_id: location,
            target: "development".into(),
            job_key: job_key.into(),
            reason: "Run part of the group".into(),
            priority: 0,
            window: None,
            full_refresh: false,
            select: owned(select),
            exclude: owned(exclude),
        },
    )
    .await
}

/// The stored request of run `run_id`.
pub(crate) async fn stored_request(store: &ControlStore, run_id: Uuid) -> RunRequest {
    let stored = rows(
        store,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await;
    serde_json::from_value(json_column(&stored[0]["request_json"])).expect("stored request")
}

/// Each member run of group run `parent`, by job, with the nodes it selects.
pub(crate) async fn member_selections(
    store: &ControlStore,
    parent: Uuid,
) -> BTreeMap<String, BTreeSet<String>> {
    rows(
        store,
        "SELECT request_json FROM sqb_runs WHERE parent_run_id=$1",
        vec![Parameter::Id(parent)],
    )
    .await
    .iter()
    .map(|row| {
        let request: RunRequest =
            serde_json::from_value(json_column(&row["request_json"])).expect("member request");
        (request.job_key.unwrap_or_default(), request.selection)
    })
    .collect()
}

/// Run the location's queued group to its end: each round claims every member ready, ends each as `outcomes` says (success when unnamed) and advances the group. The jobs claimed in each round that claimed any, in order.
pub(crate) async fn run_group_rounds(
    store: &ControlStore,
    (lease, location): (&SchedulerLease, Uuid),
    outcomes: &BTreeMap<&str, (NodeOutcome, RunOutcome)>,
) -> Vec<Vec<String>> {
    run_group_rounds_failing_audits(store, (lease, location), (outcomes, &BTreeMap::new())).await
}

/// [`run_group_rounds`], each job named in `failed_audits` first recording that end-of-build audit as failed.
pub(crate) async fn run_group_rounds_failing_audits(
    store: &ControlStore,
    (lease, location): (&SchedulerLease, Uuid),
    (outcomes, failed_audits): (&JobOutcomes<'_>, &BTreeMap<&str, (&str, Option<&str>)>),
) -> Vec<Vec<String>> {
    let limits = BTreeMap::new();
    let scope = (location, "development");
    let mut rounds: Vec<Vec<String>> = Vec::new();
    for _ in 0..GROUP_ROUNDS {
        advance_groups::<SqlRunHost>(store, lease, (&limits, scope))
            .await
            .expect("advance group");
        let mut claims = Vec::new();
        for _ in 0..GROUP_JOBS {
            claims.extend(
                claim_next_run::<SqlRunHost>(store, lease, &limits, Some(scope))
                    .await
                    .expect("claim"),
            );
        }
        let mut claimed: Vec<String> = Vec::new();
        for claim in claims {
            let job = claim.request.job_key.clone().unwrap_or_default();
            let outcome = outcomes
                .get(job.as_str())
                .copied()
                .unwrap_or((NodeOutcome::Success, RunOutcome::Success));
            for (_, audit) in failed_audits.iter().filter(|(name, _)| **name == job) {
                fail_end_audit(store, &claim, *audit).await;
            }
            finish(store, &claim, outcome).await;
            claimed.push(job);
        }
        claimed.sort();
        rounds.push(claimed);
    }
    rounds.retain(|round| !round.is_empty());
    rounds
}
