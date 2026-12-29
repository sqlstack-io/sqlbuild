//! Every outcome a worker derives, finished through the worker API as a standalone run, a group member and a member's retry.

use crate::runs::models::SqlRunHost;
use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::api::tests::helpers::{start_api, stop_api};
use crate::authorization::tests::location_helpers::create_location;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::runs::main::execution::run_execution::run_execution;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{JobRunRequest, RunChange, RunChangeRequest, RunClaim};
use crate::runs::tests::helpers::{queue, request, rows, snapshot};
use crate::runs::tests::retry_helpers::request_member_retry;
use crate::runs::tests::retry_helpers::{
    finish_as_executed, node_finished, report, skipped_because, start_group_case, view_only,
};
use crate::runs::tests::test_types::MemberRetryGroup;
use crate::scheduler::tests::contracts::helpers::{acquire_lease, hold_lease};
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::store_migrations::main::migrate_store::migrate_store;
use crate::worker::main::connect_run_process::connect_run_process;
use dagnet_api::api::errors::ClientError;
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_server::lost_runs::models::StaleClaimTimeout;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::execution::claim_next_run::claim_next_run;
use dagnet_server::runs::main::execution::run_verdict::run_verdict;
use dagnet_server::runs::models::NodeOutcome;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::{RetryMemberRequest, RetryMemberScope};
use dagnet_store::store::models::{ControlStore, Parameter};

/// A node's settled outcome and the node its skip names.
pub(crate) type NodeFact = (NodeOutcome, Option<String>);

/// How many pairs of node facts a context's runs took as their snapshot_files derived them, and what went wrong with the rest.
pub(crate) type PairResults = (usize, Vec<String>);

/// Why the server refuses a finish its node facts don't give.
pub(crate) const FACTS_REFUSAL: &str = "run outcome does not match its completed node facts";

/// Every node outcome the API documents, read from its schema, so a new outcome joins the matrix without a change here.
pub(crate) fn every_node_outcome() -> Vec<NodeOutcome> {
    let schema = serde_json::to_value(<NodeOutcome as utoipa::PartialSchema>::schema())
        .expect("node outcome schema");
    serde_json::from_value(schema["enum"].clone()).expect("every documented node outcome")
}

/// Each node fact a run's node can settle with: every outcome with no cause, and a skip naming the run's first node, its last node, and a node outside the run.
pub(crate) fn node_facts(selection: &[String], outside: &str) -> Vec<NodeFact> {
    let causes = [
        selection.first().cloned(),
        selection.last().cloned(),
        Some(outside.to_owned()),
    ];
    every_node_outcome()
        .into_iter()
        .map(|outcome| (outcome, None))
        .chain(causes.map(|cause| (NodeOutcome::Skipped, cause)))
        .collect()
}

/// Every pair of facts over `selection`: its first node settles with the first fact and every other node with the second, unless the run's execution already skipped it.
pub(crate) fn fact_pairs(
    selection: &[String],
    (outside, skipped): (&str, &BTreeMap<String, String>),
) -> Vec<BTreeMap<String, NodeFact>> {
    let facts = node_facts(selection, outside);
    facts
        .iter()
        .flat_map(|first| facts.iter().map(move |rest| (first, rest)))
        .map(|(first, rest)| {
            selection
                .iter()
                .zip(std::iter::once(first).chain(std::iter::repeat(rest)))
                .map(|(node, fact)| {
                    let fact = skipped.get(node).map_or_else(
                        || fact.clone(),
                        |cause| (NodeOutcome::Skipped, Some(cause.clone())),
                    );
                    (node.clone(), fact)
                })
                .collect()
        })
        .collect()
}

/// The status a run keeps after a finish of `outcome` over `facts`: a group member's failure is blocked when every node it did not build was skipped because a node outside it did not succeed.
pub(crate) fn expected_status(
    member: bool,
    (outcome, facts): (RunOutcome, &BTreeMap<String, NodeFact>),
) -> &'static str {
    let held_back = |(settled, cause): &NodeFact| {
        *settled == NodeOutcome::Skipped
            && cause
                .as_ref()
                .is_some_and(|cause| !facts.contains_key(cause))
    };
    let blocked = member
        && outcome == RunOutcome::Failed
        && facts.values().any(held_back)
        && facts.values().all(|fact| {
            held_back(fact) || matches!(fact.0, NodeOutcome::Success | NodeOutcome::Warn)
        });
    [outcome, RunOutcome::Blocked][usize::from(blocked)].as_str()
}

/// Every pair over a standalone run of customers and orders, with inventory outside it, on a fresh store of `backend`.
pub(crate) fn finish_standalone_pairs_on(backend: Backend) -> PairResults {
    run(async {
        let fixture = open_test_store(backend).await.expect("required backend");
        let store = &fixture.store;
        migrate_store(store).await.expect("migrate");
        let api = start_api(store).await;
        let location = create_location(store, "orders", "test-admin")
            .await
            .expect("location");
        let published = publish_snapshot(store, &snapshot(location))
            .await
            .expect("publish");
        let lease = acquire_lease(store, (Uuid::now_v7(), None))
            .await
            .expect("acquire")
            .expect("leader");
        let holder = hold_lease(store, &lease);
        let selection = ["customers".to_owned(), "orders".to_owned()];
        let mut results: PairResults = (0, Vec::new());
        for (number, facts) in fact_pairs(&selection, ("inventory", &BTreeMap::new()))
            .into_iter()
            .enumerate()
        {
            queue(
                store,
                &request(
                    (location, published.snapshot_id),
                    0x7000 + number as u128,
                    0,
                    &["customers", "orders"],
                ),
            )
            .await;
            let claim = claim_next_run::<SqlRunHost>(store, &lease, &BTreeMap::new(), None)
                .await
                .expect("claim")
                .expect("work");
            let finished = finish_through_api(store, ((&api.url, false), &claim), &facts).await;
            record(&mut results, &facts, finished.map(|_| ()));
        }
        holder.abort();
        stop_api(api).await;
        close_test_store(fixture).await;
        results
    })
}

/// Every pair over the staging member of a fresh run of DuckShop's member-retry group, or over a person's `retry` of it once it failed, with orders, the marts member's node, outside it, on a fresh store of `backend`. Marts starts after the member whatever its outcome, as the group's default failure policy continues independent work, and holds orders back exactly when customers, which orders reads, did not build, naming the node its skip started from.
pub(crate) fn finish_member_pairs_on(
    backend: Backend,
    retry: Option<RetryMemberScope>,
) -> PairResults {
    run(async {
        let fixture = open_test_store(backend).await.expect("required backend");
        let store = &fixture.store;
        migrate_store(store).await.expect("migrate");
        let api = start_api(store).await;
        let group =
            start_group_case(store, ("member_retry_request.json", false, view_only())).await;
        let holder = hold_lease(store, &group.lease);
        finish_as_executed(store, (&group.staging, RunOutcome::Success)).await;
        release_downstream(store, &group).await;
        let mut results: PairResults = (0, Vec::new());
        for pair in 0..pair_count() {
            let claim = member_claim(store, (&group, retry)).await;
            let skipped = execution_skips(store, &claim).await;
            let selection: Vec<String> = claim.request.selection.iter().cloned().collect();
            let facts = fact_pairs(&selection, ("orders", &skipped)).swap_remove(pair);
            let finished = finish_through_api(store, ((&api.url, true), &claim), &facts).await;
            let held_back = release_downstream(store, &group)
                .await
                .get("orders")
                .cloned();
            let expected = held_back_by(&facts, "customers");
            let downstream = finished.and_then(|status| {
                (held_back == expected).then_some(()).ok_or_else(|| {
                    format!("{status}: marts held orders back by {held_back:?}, not {expected:?}")
                })
            });
            record(&mut results, &facts, downstream);
        }
        holder.abort();
        stop_api(api).await;
        close_test_store(fixture).await;
        results
    })
}

/// The node that holds back what reads `node` in a later member, when `node` did not build: the root its build recorded as its cause, else `node` itself, whether it failed or skipped on purpose.
fn held_back_by(facts: &BTreeMap<String, NodeFact>, node: &str) -> Option<String> {
    let (outcome, cause) = &facts[node];
    (!matches!(outcome, NodeOutcome::Success | NodeOutcome::Warn))
        .then(|| cause.clone().unwrap_or_else(|| node.to_owned()))
}

/// How many pairs of node facts each context finishes.
fn pair_count() -> usize {
    let facts = node_facts(&[], "");
    facts.len() * facts.len()
}

/// Count `checked` as accepted, or keep what went wrong with `facts`.
fn record(
    results: &mut PairResults,
    facts: &BTreeMap<String, NodeFact>,
    checked: Result<(), String>,
) {
    results.0 += usize::from(checked.is_ok());
    results
        .1
        .extend(checked.err().map(|failure| format!("{facts:?}: {failure}")));
}

/// The claim a worker finishes: the group's next staging member, or a person's `retry` of it once its first attempt failed.
async fn member_claim(
    store: &ControlStore,
    (group, retry): (&MemberRetryGroup, Option<RetryMemberScope>),
) -> RunClaim {
    let scope = (group.location_id, "development");
    let group_run = Uuid::now_v7();
    assert!(
        request_job_run(
            store,
            (&group.context, None),
            &JobRunRequest {
                run_id: group_run,
                location_id: group.location_id,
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
        .expect("request group"),
        "group queued"
    );
    advance_groups::<SqlRunHost>(store, &group.lease, (&BTreeMap::new(), scope))
        .await
        .expect("start group");
    let staging = claim_next_run::<SqlRunHost>(store, &group.lease, &BTreeMap::new(), Some(scope))
        .await
        .expect("claim staging")
        .expect("staging ready");
    let Some(retry) = retry else {
        return staging;
    };
    for change in [
        RunChange::Started,
        node_finished("customers", NodeOutcome::Failed),
        skipped_because("inventory", "customers"),
        node_finished("products", NodeOutcome::Success),
        RunChange::Finished {
            outcome: RunOutcome::Failed,
            reason: "customers failed".into(),
            reason_code: None,
            exit_code: Some(1),
            help: None,
        },
    ] {
        report(store, &staging, change).await;
    }
    advance_groups::<SqlRunHost>(store, &group.lease, (&BTreeMap::new(), scope))
        .await
        .expect("advance after the failure");
    assert!(
        request_member_retry(
            store,
            (&group.context, group.people.0),
            &RetryMemberRequest {
                run_id: Uuid::now_v7(),
                job_group_run_id: group_run,
                job_key: "staging_job".into(),
                scope: retry,
                reason: "Retried from the web UI".into(),
            },
        )
        .await
        .expect("retry"),
        "retry queued"
    );
    claim_next_run::<SqlRunHost>(store, &group.lease, &BTreeMap::new(), Some(scope))
        .await
        .expect("claim retry")
        .expect("retry ready")
}

/// The nodes the execution of `claim` skips before its worker starts, by the node that caused each.
async fn execution_skips(store: &ControlStore, claim: &RunClaim) -> BTreeMap<String, String> {
    let execution = run_execution(
        store,
        (claim.request.run_id, claim.claim_id),
        StaleClaimTimeout::default(),
    )
    .await
    .expect("execution")
    .expect("claimed");
    crate::runs::tests::helpers::core_skips(store, &execution).await
}

/// Advance the group and run the member it starts now to the outcome its node facts give. The nodes that member's execution held back, by their cause.
async fn release_downstream(
    store: &ControlStore,
    group: &MemberRetryGroup,
) -> BTreeMap<String, String> {
    let scope = (group.location_id, "development");
    advance_groups::<SqlRunHost>(store, &group.lease, (&BTreeMap::new(), scope))
        .await
        .expect("advance");
    let claim = claim_next_run::<SqlRunHost>(store, &group.lease, &BTreeMap::new(), Some(scope))
        .await
        .expect("claim")
        .expect("the group starts its next member");
    let skipped = execution_skips(store, &claim).await;
    let facts: BTreeMap<String, NodeFact> = claim
        .request
        .selection
        .iter()
        .map(|node| {
            let cause = skipped.get(node).cloned();
            let outcome = cause
                .as_ref()
                .map_or(NodeOutcome::Success, |_| NodeOutcome::Skipped);
            (node.clone(), (outcome, cause))
        })
        .collect();
    let (outcome, reason) = run_verdict(&facts, &BTreeSet::new());
    report(store, &claim, RunChange::Started).await;
    for (node, (settled, cause)) in &facts {
        let change = cause.as_ref().map_or_else(
            || node_finished(node, *settled),
            |cause| skipped_because(node, cause),
        );
        report(store, &claim, change).await;
    }
    report(
        store,
        &claim,
        RunChange::Finished {
            outcome,
            reason: reason.unwrap_or_else(|| "completed".into()),
            reason_code: None,
            exit_code: Some(0),
            help: None,
        },
    )
    .await;
    skipped
}

/// The worker of `claim` reports `facts` through the API at `url`, then finishes: a finish the facts don't give is refused, saying why, and the one `run_verdict` derives is accepted and kept as `expected_status` gives it. The status kept.
async fn finish_through_api(
    store: &ControlStore,
    ((url, member), claim): ((&str, bool), &RunClaim),
    facts: &BTreeMap<String, NodeFact>,
) -> Result<&'static str, String> {
    let identity = (claim.request.run_id, claim.claim_id);
    let token = issue_token(
        store,
        &AuditContext {
            actor: "test-admin".into(),
            granting_role: "admin".into(),
            request_id: Uuid::now_v7(),
            ip_address: None,
        },
        CredentialScope::Run {
            run_id: identity.0,
            claim_id: identity.1,
        },
        chrono::Utc::now() + chrono::Duration::hours(1),
    )
    .await
    .expect("worker token");
    let worker = connect_worker(url, &token.bearer, identity).expect("worker client");
    let report = |change| RunChangeRequest {
        event_id: Uuid::now_v7(),
        run_id: identity.0,
        claim_id: Some(identity.1),
        change,
    };
    let mut changes = vec![report(RunChange::Started)];
    changes.extend(facts.iter().map(|(node, (outcome, cause))| {
        report(RunChange::NodeFinished {
            node_key: node.clone(),
            outcome: *outcome,
            rows_affected: None,
            table_rows: None,
            no_change_reason: None,
            error_code: None,
            skipped_because_of: cause.clone(),
            error_message: None,
            phase: None,
            action: None,
            warnings: Vec::new(),
            soft_skip: false,
        })
    }));
    worker
        .report_batch(&changes)
        .await
        .map_err(|error| format!("node facts: {error}"))?;
    let (outcome, reason) = run_verdict(facts, &BTreeSet::new());
    let finished = |outcome| {
        report(RunChange::Finished {
            outcome,
            reason: reason.clone().unwrap_or_else(|| "completed".into()),
            reason_code: None,
            exit_code: Some(0),
            help: None,
        })
    };
    for wrong in [RunOutcome::Success, RunOutcome::Warn]
        .into_iter()
        .filter(|wrong| *wrong != outcome)
    {
        let refused = worker.report_batch(&[finished(wrong)]).await;
        matches!(
            &refused,
            Err(ClientError::Refused { status: reqwest::StatusCode::BAD_REQUEST, reason, .. })
                if reason == FACTS_REFUSAL
        )
        .then_some(())
        .ok_or_else(|| format!("{wrong:?} is refused, saying why: {refused:?}"))?;
    }
    worker
        .report_batch(&[finished(outcome)])
        .await
        .map_err(|error| format!("the server refused {outcome:?}: {error}"))?;
    let stored = rows(
        store,
        "SELECT status FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(identity.0)],
    )
    .await;
    let status = stored[0]["status"].as_str();
    let expected = expected_status(member, (outcome, facts));
    (status == Some(expected))
        .then_some(expected)
        .ok_or_else(|| format!("kept {status:?} for {outcome:?}, not {expected}"))
}
