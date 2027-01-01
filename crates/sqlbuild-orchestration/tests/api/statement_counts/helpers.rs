//! A production-sized target and the store statements a person's reads of it issue.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::tests::warehouse_history_helpers::{batch, cost_observations, fixture};
use crate::runs::main::requests::check_adhoc_run::check_adhoc_run;
use crate::runs::main::requests::request_job_run::request_job_run;
use crate::runs::models::{AdhocCheckRequest, JobRunRequest, RunRecord};
use crate::runs::tests::helpers::{request, request_runs, rows, snapshot};
use crate::runs::tests::test_types::ExactKeyPlanner;
use crate::scheduler::tests::contracts::helpers::acquire_lease;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::warehouse_history::main::costs::read_person_cost_summary::read_person_cost_summary;
use crate::warehouse_metadata::main::ingest::ingest_resource_costs::ingest_resource_costs;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_server::acknowledgements::constants::{ATTENTION_EVENTS, RUN_EVENTS};
use dagnet_server::acknowledgements::main::acknowledge_person_attention::acknowledge_person_attention;
use dagnet_server::acknowledgements::main::acknowledge_person_run::acknowledge_person_run;
use dagnet_server::acknowledgements::main::list_person_acknowledgements::list_person_acknowledgements;
use dagnet_server::acknowledgements::main::list_person_attention_acknowledgements::list_person_attention_acknowledgements;
use dagnet_server::acknowledgements::models::{
    AcknowledgementRequest, AttentionAcknowledgementRequest, AttentionSnooze,
};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::list_person_jobs::list_person_jobs;
use dagnet_server::declarations::main::list_person_triggers::list_person_triggers;
use dagnet_server::declarations::models::ServerJobConcurrencyCaps;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::execution::advance_groups::advance_groups;
use dagnet_server::runs::main::person::list_person_node_changes::list_person_node_changes;
use dagnet_server::runs::main::person::list_person_run_family::list_person_run_family;
use dagnet_server::runs::main::person::list_person_runs::list_person_runs;
use dagnet_server::runs::models::RunKind;
use dagnet_server::runs::types::RunsListing;
use dagnet_server::scheduler::main::list_person_target_ticks::list_person_target_ticks;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use dagnet_store::store::testing::STATEMENTS;
use dagnet_store::store::testing::with_database_clock;

/// Nodes in the target, like the production-scale project.
pub(crate) const NODES: usize = 3_000;
/// Jobs in the nightly group, one schedule each.
pub(crate) const JOBS: usize = 20;
/// Versions the nightly group ran on, one group run each.
pub(crate) const GROUP_VERSIONS: usize = 5;
/// Manual runs, a full page, each acknowledged and costed.
pub(crate) const RUNS: usize = 1_000;
/// Ticks each schedule recorded.
pub(crate) const TICKS: usize = 200;

/// Publishes the wide target, fills it, then counts every read's statements by name.
pub(crate) async fn production_target(
    store: &ControlStore,
    (person, scope): ((&AuditContext, Uuid), (Uuid, &str)),
    session_id: Uuid,
) -> BTreeMap<&'static str, usize> {
    let (location, target) = scope;
    let mut input = wide_input(location);
    let first = publish_snapshot(store, &input)
        .await
        .expect("wide snapshot");
    let manual: Vec<Uuid> = (0..RUNS)
        .map(|index| Uuid::from_u128(0x5e_0000 + index as u128))
        .collect();
    // Below the group's members, so the queue lists those first.
    let queued: Vec<_> = manual
        .iter()
        .map(|run_id| {
            request(
                (location, first.snapshot_id),
                run_id.as_u128(),
                -1,
                &["customers"],
            )
        })
        .collect();
    request_runs(store, &queued).await;
    seed_acknowledgements(store, person, (location, target), &manual).await;
    let group_run = with_database_clock(chrono::Utc::now(), async {
        let mut group_run = Uuid::nil();
        let mut lease = acquire_lease(store, (Uuid::now_v7(), None))
            .await
            .expect("elect")
            .expect("leader");
        let limits = BTreeMap::new();
        for version in 0..GROUP_VERSIONS {
            group_run = Uuid::now_v7();
            input.generation += 1;
            let changed = input.nodes.get_mut("wide_0000").expect("wide node");
            changed.compiled_sql = Some(format!("select {version} as id"));
            publish_snapshot(store, &input).await.expect("new version");
            request_job_run(
                store,
                (person.0, None),
                &JobRunRequest {
                    run_id: group_run,
                    location_id: location,
                    target: target.into(),
                    job_key: "nightly".into(),
                    reason: "Build the nightly group".into(),
                    priority: 0,
                    window: None,
                    full_refresh: false,
                    select: Vec::new(),
                    exclude: Vec::new(),
                },
            )
            .await
            .expect("nightly group");
            lease = renew_lease(store, &lease).await.expect("renew");
            advance_groups::<SqlRunHost>(store, &lease, (&limits, scope))
                .await
                .expect("start group");
        }
        group_run
    })
    .await;
    let snooze = AttentionSnooze::parse("24h").expect("snooze");
    let first_tick = seed_ticks(store, scope).await;
    // The target's ticks since a time are every schedule's, newest first.
    let recent = list_person_target_ticks::<crate::authorization::models::Action>(
        store,
        person,
        (
            scope,
            (first_tick - chrono::Duration::seconds(9 * 60 + 30), 1000),
        ),
        DefaultRole::None,
    )
    .await
    .expect("recent ticks");
    assert_eq!(
        recent.len(),
        JOBS * 10,
        "ten minutes of each schedule's ticks"
    );
    assert!(
        recent
            .windows(2)
            .all(|pair| pair[0].scheduled_for >= pair[1].scheduled_for)
    );
    // The limit is per schedule: a shared cap would return 50 ticks of a few schedules instead.
    let capped = list_person_target_ticks::<crate::authorization::models::Action>(
        store,
        person,
        (scope, (first_tick - chrono::Duration::days(1), 50)),
        DefaultRole::None,
    )
    .await
    .expect("capped ticks");
    let per_trigger = capped
        .iter()
        .fold(BTreeMap::<Uuid, usize>::new(), |mut counts, tick| {
            *counts.entry(tick.trigger_id).or_default() += 1;
            counts
        });
    assert_eq!(
        (
            per_trigger.len(),
            per_trigger.values().max(),
            per_trigger.values().min()
        ),
        (JOBS, Some(&50), Some(&50)),
        "each schedule's newest 50 ticks"
    );
    seed_costs(store, scope, (session_id, input.generation), &manual).await;

    count_reads(store, (person, scope), (manual[0], group_run, snooze)).await
}

/// Counts the store statements each read of the filled target issues.
// Boxed by a plain function, so these reads' futures sit in their own poll frame: inline, they made the caller's frame
// big enough that starting the group runs overflowed the 2 MiB test thread stack in debug builds.
fn count_reads<'a>(
    store: &'a ControlStore,
    (person, scope): ((&'a AuditContext, Uuid), (Uuid, &'a str)),
    (acknowledged_run, group_run, snooze): (Uuid, Uuid, AttentionSnooze),
) -> Pin<Box<dyn Future<Output = BTreeMap<&'static str, usize>> + 'a>> {
    let (location, target) = scope;
    Box::pin(async move {
        let mut counts = BTreeMap::new();
        let (_, statements) = counted(
            acknowledge_person_run::<crate::authorization::models::Action>(
                store,
                person,
                (
                    location,
                    target,
                    &AcknowledgementRequest {
                        event_id: Uuid::now_v7(),
                        run_id: acknowledged_run,
                        acknowledged: false,
                    },
                ),
                DefaultRole::None,
            ),
        )
        .await;
        counts.insert("run acknowledgement write", statements);
        let (_, statements) = counted(acknowledge_person_attention::<
            crate::authorization::models::Action,
        >(
            store,
            person,
            (location, target, &condition(RUNS)),
            (DefaultRole::None, snooze),
        ))
        .await;
        counts.insert("condition acknowledgement write", statements);
        let (listed, statements) = counted(list_person_acknowledgements::<
            crate::authorization::models::Action,
        >(store, person, scope, DefaultRole::None))
        .await;
        assert_eq!(listed.expect("run acknowledgements").len(), RUNS - 1);
        counts.insert("run acknowledgement list", statements);
        let (listed, statements) = counted(list_person_attention_acknowledgements::<
            crate::authorization::models::Action,
        >(
            store, person, scope, (DefaultRole::None, snooze)
        ))
        .await;
        assert_eq!(
            listed
                .expect("condition acknowledgements")
                .acknowledgements
                .len(),
            RUNS + 1
        );
        counts.insert("condition acknowledgement list", statements);
        let (listed, statements) = counted(list_person_runs::<Action, SqlRunHost>(
            store,
            person,
            (location, target, RunsListing::Newest(1000, None)),
            DefaultRole::None,
        ))
        .await;
        let listed = listed.expect("newest runs").runs;
        assert_eq!(listed.len(), 1000);
        assert_eq!(
            started_groups(&listed),
            1,
            "the first group run holds every node's claim"
        );
        counts.insert("runs listing", statements);
        let (queue, statements) = counted(list_person_runs::<Action, SqlRunHost>(
            store,
            person,
            (location, target, RunsListing::Queue(1000)),
            DefaultRole::None,
        ))
        .await;
        assert_eq!(queue.expect("queue").runs.len(), 1000);
        counts.insert("queue listing", statements);
        let (read, statements) = counted(timeline(store, person, scope)).await;
        counts.insert("timeline", statements);
        assert!(
            read.0 > RUNS,
            "the timeline reads past the first page of runs"
        );
        assert_eq!(
            (read.1, read.2, read.3),
            (JOBS + 1, JOBS, JOBS * TICKS),
            "jobs, schedules and ticks the timeline read"
        );
        let (summary, statements) = counted(read_person_cost_summary(
            store,
            person,
            scope,
            (7, DefaultRole::None),
        ))
        .await;
        assert_eq!(summary.expect("cost summary").runs, RUNS as i64);
        counts.insert("cost summary", statements);
        // A node in every job run couldn't run for a missing secret: their messages are read together, not per run.
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_run_nodes SET status='failed', error_code=$2, started_at=NULL \
             WHERE run_id IN (SELECT run_id FROM sqb_runs WHERE parent_run_id=$1) AND kind='node' \
             AND node_key=(SELECT MIN(m.node_key) FROM sqb_run_nodes m WHERE m.run_id=sqb_run_nodes.run_id AND m.kind='node')",
            vec![Parameter::Id(group_run), Parameter::Text("D012".into())],
        )
        .await
        .expect("missing secrets");
        commit(transaction).await.expect("commit");
        let (members, statements) = counted(list_person_node_changes::<Action, SqlRunHost>(
            store,
            person,
            ((location, target, group_run), None),
            DefaultRole::None,
        ))
        .await;
        let members = members.expect("group run nodes").expect("group run");
        assert_eq!(
            (
                members.full,
                members.runs.len(),
                members
                    .runs
                    .iter()
                    .map(|run| run.nodes.len())
                    .sum::<usize>()
            ),
            (true, JOBS + 1, NODES * 2),
            "the group run's own rows and its job runs' rows, each run once"
        );
        counts.insert("group run nodes", statements);
        // One node in each job run changed since the version just read: only those rows come back, in as many statements.
        let version = members.version;
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_run_nodes SET changed_storage_id=$2 \
             WHERE run_id IN (SELECT run_id FROM sqb_runs WHERE parent_run_id=$1) AND kind='node' \
             AND node_key=(SELECT MIN(m.node_key) FROM sqb_run_nodes m WHERE m.run_id=sqb_run_nodes.run_id AND m.kind='node')",
            vec![Parameter::Id(group_run), Parameter::Integer(version + 1)],
        )
        .await
        .expect("node changes");
        commit(transaction).await.expect("commit");
        let (changes, statements) = counted(list_person_node_changes::<Action, SqlRunHost>(
            store,
            person,
            ((location, target, group_run), Some(version)),
            DefaultRole::None,
        ))
        .await;
        let changes = changes.expect("group run node changes").expect("group run");
        assert_eq!(
            (
                changes.full,
                changes.runs.len(),
                changes
                    .runs
                    .iter()
                    .map(|run| run.nodes.len())
                    .sum::<usize>()
            ),
            (false, JOBS, JOBS),
            "one changed row in each job run"
        );
        counts.insert("group run node changes", statements);
        // The group run's page reads its family whole once; while its job runs wait in the queue, a read at that version
        // carries the group run alone, and once every run has ended, none.
        let (live, _) = counted(list_person_run_family::<Action, SqlRunHost>(
            store,
            person,
            ((location, target, group_run), None),
            DefaultRole::None,
        ))
        .await;
        let live = live.expect("live group run family").expect("group run");
        let (waiting, _) = counted(list_person_run_family::<Action, SqlRunHost>(
            store,
            person,
            ((location, target, group_run), Some(live.version)),
            DefaultRole::None,
        ))
        .await;
        let waiting = waiting.expect("waiting family").expect("group run");
        assert_eq!(
            (
                waiting.full,
                waiting
                    .runs
                    .iter()
                    .map(|run| run.run_id)
                    .collect::<Vec<_>>(),
                waiting.run_ids.len()
            ),
            (false, vec![group_run], JOBS + 1),
            "a page reads queued job runs again only when they move"
        );
        let transaction = begin(store, TransactionMode::Write).await.expect("begin");
        let (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET status='success', ended_at=queued_at WHERE run_id=$1 OR parent_run_id=$1",
            vec![Parameter::Id(group_run)],
        )
        .await
        .expect("settle the group");
        commit(transaction).await.expect("commit");
        let (family, statements) = counted(list_person_run_family::<Action, SqlRunHost>(
            store,
            person,
            ((location, target, group_run), None),
            DefaultRole::None,
        ))
        .await;
        let family = family.expect("group run family").expect("group run");
        assert_eq!(
            (family.full, family.runs.len()),
            (true, JOBS + 1),
            "the group run and its job runs"
        );
        counts.insert("run family", statements);
        let (settled, statements) = counted(list_person_run_family::<Action, SqlRunHost>(
            store,
            person,
            ((location, target, group_run), Some(family.version)),
            DefaultRole::None,
        ))
        .await;
        let settled = settled.expect("settled family").expect("group run");
        assert_eq!(
            (settled.full, settled.runs.len(), settled.run_ids.len()),
            (false, 0, JOBS + 1),
            "a settled page reads no run again"
        );
        counts.insert("settled run family", statements);
        // Every node after the first job's slice reads `wide_0000`, so this selects all but that slice.
        let (check, statements) = counted(check_adhoc_run(
            store,
            person,
            &ExactKeyPlanner,
            &AdhocCheckRequest {
                location_id: location,
                target: target.into(),
                command: vec!["build".into(), "wide_0000+".into()],
                priority: 0,
            },
        ))
        .await;
        let check = check.expect("ad-hoc check");
        assert_eq!(
            (check.error, check.selection.len()),
            (None, NODES - NODES / JOBS + 1),
            "the check resolves the selection over the whole target"
        );
        counts.insert("ad-hoc run check", statements);
        // A started group run's live node counts cost the listing one statement, whether one group run started or every one
        // did, and a listing with none started reads nothing for them.
        let listing = || async {
            let (listed, statements) = counted(list_person_runs::<Action, SqlRunHost>(
                store,
                person,
                (location, target, RunsListing::Newest(1000, None)),
                DefaultRole::None,
            ))
            .await;
            (
                started_groups(&listed.expect("newest runs").runs),
                statements,
            )
        };
        let set_groups = |status: &'static str| async move {
            let transaction = begin(store, TransactionMode::Write).await.expect("begin");
            let (transaction, _) = query(
                transaction,
                &format!(
                    "UPDATE sqb_runs SET status='{status}', started_at=queued_at, ended_at=NULL \
                     WHERE kind='group' AND location_id=$1 AND target=$2"
                ),
                vec![Parameter::Id(location), Parameter::Text(target.into())],
            )
            .await
            .expect("group runs");
            commit(transaction).await.expect("commit");
        };
        set_groups("running").await;
        let every = listing().await;
        set_groups("success").await;
        let none = listing().await;
        assert_eq!(
            (every, none),
            (
                (GROUP_VERSIONS, counts["runs listing"]),
                (0, counts["runs listing"] - 1)
            ),
            "a listing's statements for started group runs, with every one started and with none"
        );
        counts
    })
}

/// The listed group runs that started and have not ended.
fn started_groups(runs: &[RunRecord]) -> usize {
    runs.iter()
        .filter(|run| {
            run.kind == RunKind::JobGroup
                && run.status != RunStatus::Queued
                && !run.status.is_terminal()
        })
        .count()
}

/// The UI's timeline reads over this target: both pages of runs, the jobs, the triggers and the target's ticks.
pub(crate) async fn timeline(
    store: &ControlStore,
    person: (&AuditContext, Uuid),
    (location, target): (Uuid, &str),
) -> (usize, usize, usize, usize) {
    let newest = |before| {
        list_person_runs::<Action, SqlRunHost>(
            store,
            person,
            (location, target, RunsListing::Newest(1000, before)),
            DefaultRole::None,
        )
    };
    let first = newest(None).await.expect("newest runs").runs;
    let last = first.last().expect("a full page");
    let second = newest(Some((last.queued_at, last.run_id)))
        .await
        .expect("older runs")
        .runs;
    assert!(second.len() < 1000, "the second page is the last");
    let jobs = list_person_jobs::<Action, SqlRunHost>(
        store,
        person,
        (location, target),
        (DefaultRole::None, &ServerJobConcurrencyCaps::default()),
    )
    .await
    .expect("jobs");
    let triggers = list_person_triggers::<Action, SqlRunHost>(
        store,
        person,
        (location, target),
        DefaultRole::None,
    )
    .await
    .expect("triggers");
    let since = chrono::Utc::now() - chrono::Duration::days(2);
    let ticks = list_person_target_ticks::<crate::authorization::models::Action>(
        store,
        person,
        ((location, target), (since, 200)),
        DefaultRole::None,
    )
    .await
    .expect("ticks")
    .len();
    (
        first.len() + second.len(),
        jobs.len(),
        triggers.len(),
        ticks,
    )
}

/// The value `read` returns and the store statements it issued.
pub(crate) async fn counted<T>(read: impl Future<Output = T>) -> (T, usize) {
    STATEMENTS
        .scope(Cell::new(0), async {
            let value = read.await;
            (value, STATEMENTS.with(Cell::get))
        })
        .await
}

/// The seeded target with 3,000 wide models, 20 jobs of 150 models in a nightly group, and a daily schedule per job.
pub(crate) fn wide_input(location: Uuid) -> SnapshotInput {
    let mut input = snapshot(location);
    input.generation = 2;
    let names: Vec<String> = (0..NODES).map(|index| format!("wide_{index:04}")).collect();
    for (index, name) in names.iter().enumerate() {
        // Every later slice reads the first one, so each job after the first depends on it.
        let deps: Vec<&str> = (index >= NODES / JOBS)
            .then_some("wide_0000")
            .into_iter()
            .collect();
        input.nodes.insert(
            name.clone(),
            SnapshotNode {
                kind: "model".into(),
                definition: json!({"materialization": "table", "deps": deps}),
                raw_sql: Some("select 1 as id".into()),
                compiled_sql: Some("select 1 as id".into()),
                python_source: None,
            },
        );
    }
    let job = |index: usize| format!("job_{index:02}");
    let jobs: serde_json::Map<String, Value> = (0..JOBS)
        .map(|index| {
            let selection = &names[index * NODES / JOBS..(index + 1) * NODES / JOBS];
            (
                job(index),
                json!({"description": "Build a slice", "selection": selection}),
            )
        })
        .collect();
    let members: serde_json::Map<String, Value> = (0..JOBS)
        .map(|index| {
            (
                job(index),
                json!(
                    (index > 0)
                        .then(|| job(0))
                        .into_iter()
                        .collect::<Vec<String>>()
                ),
            )
        })
        .collect();
    let schedules: serde_json::Map<String, Value> = (0..JOBS)
        .map(|index| {
            (
                format!("{}_daily", job(index)),
                json!({"description": "Daily", "job_key": job(index),
                "schedule": {"kind": "cron", "expression": "0 2 * * *", "timezone": "UTC"}}),
            )
        })
        .collect();
    input.documents.insert("jobs".into(), Value::Object(jobs));
    input.documents.insert(
        "groups".into(),
        json!({"nightly": {"description": "Every slice",
        "selection": names, "jobs": members}}),
    );
    input
        .documents
        .insert("triggers".into(), Value::Object(schedules));
    input
}

/// A condition on one wide model, as the Overview acknowledges it.
pub(crate) fn condition(index: usize) -> AttentionAcknowledgementRequest {
    AttentionAcknowledgementRequest {
        event_id: Uuid::now_v7(),
        key: format!("stale_node:wide_{index:04}"),
        shape: json!({"nodes": 1}),
        acknowledged: true,
        reason: None,
        withdraws: None,
    }
}

/// Each run, and a condition per run, acknowledged by the person, as the acknowledgement writes record them.
pub(crate) async fn seed_acknowledgements(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location, target): (Uuid, &str),
    runs: &[Uuid],
) {
    let actor = AuditContext {
        actor: format!("principal:{principal}"),
        ..context.clone()
    };
    for batch in runs.iter().enumerate().collect::<Vec<_>>().chunks(20) {
        let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
        for &(index, run_id) in batch {
            let request = AcknowledgementRequest {
                event_id: Uuid::now_v7(),
                run_id: *run_id,
                acknowledged: true,
            };
            transaction = append_audit(
                transaction,
                &actor,
                (request.event_id, RUN_EVENTS.acknowledged),
                (
                    json!({"location_id": location, "target": target, "run_id": run_id, "request": request}),
                    json!({"acknowledged": false}),
                    json!({"acknowledged": true}),
                ),
            )
            .await
            .expect("run acknowledgement");
            let request = condition(index);
            transaction = append_audit(
                transaction,
                &actor,
                (request.event_id, ATTENTION_EVENTS.acknowledged),
                (
                    json!({"location_id": location, "target": target, "key": request.key, "shape": request.shape,
                        "reason": null, "request": request}),
                    json!({"acknowledged": false, "shape": null}),
                    json!({"acknowledged": true, "shape": request.shape}),
                ),
            )
            .await
            .expect("condition acknowledgement");
        }
        commit(transaction).await.expect("commit acknowledgements");
    }
}

/// `TICKS` recorded ticks a minute apart for every schedule of the target; returns the newest tick's time.
pub(crate) async fn seed_ticks(
    store: &ControlStore,
    (location, target): (Uuid, &str),
) -> chrono::DateTime<chrono::Utc> {
    let triggers = rows(
        store,
        "SELECT trigger_id FROM sqb_triggers WHERE location_id=$1 AND target=$2 AND kind='schedule'",
        vec![Parameter::Id(location), Parameter::Text(target.into())],
    )
    .await;
    assert_eq!(triggers.len(), JOBS);
    let start = chrono::Utc::now() - chrono::Duration::days(1);
    let mut transaction = begin(store, TransactionMode::Write).await.expect("begin");
    for trigger in triggers {
        let trigger_id: Uuid =
            serde_json::from_value(trigger["trigger_id"].clone()).expect("trigger");
        let mut values = Vec::new();
        let mut parameters = vec![Parameter::Id(trigger_id)];
        for tick in 0..TICKS {
            values.push(format!(
                "(${},$1,${},${},1,'covered')",
                parameters.len() + 1,
                parameters.len() + 2,
                parameters.len() + 2
            ));
            parameters.push(Parameter::Id(Uuid::now_v7()));
            parameters.push(Parameter::Time(
                start - chrono::Duration::minutes(i64::try_from(tick).expect("tick")),
            ));
        }
        (transaction, _) = query(
            transaction,
            &format!(
                "INSERT INTO sqb_ticks (tick_id,trigger_id,scheduled_for,evaluated_at,epoch,outcome) VALUES {}",
                values.join(",")
            ),
            parameters,
        )
        .await
        .expect("ticks");
    }
    commit(transaction).await.expect("commit ticks");
    start
}

/// A total and one model's cost for every manual run, started an hour ago.
pub(crate) async fn seed_costs(
    store: &ControlStore,
    scope: (Uuid, &str),
    (session_id, generation): (Uuid, i64),
    runs: &[Uuid],
) {
    let base = fixture("resource_cost_history.json")["record"].clone();
    for (chunk_index, chunk) in runs.chunks(250).enumerate() {
        let mut observations = Vec::new();
        for (offset, run_id) in chunk.iter().enumerate() {
            let index = chunk_index * 250 + offset;
            observations.push(json!({"observation_id": format!("total-{index}"), "hours_ago": 1,
                "run_id": format!("build-{index}"), "orchestration_run_id": run_id, "resource_type": "_total",
                "resource_name": format!("build-{index}"), "warehouse_name": "", "warehouse_size": "",
                "warehouse_type": null, "cluster_number": null}));
            observations.push(
                json!({"observation_id": format!("model-{index}"), "hours_ago": 1,
                "run_id": format!("build-{index}"), "orchestration_run_id": run_id,
                "resource_name": format!("wide_{index:04}")}),
            );
        }
        let records = cost_observations(&json!({"record": base, "observations": observations}));
        let mut costs = batch(session_id, "resource_costs", records);
        // The batch reads the newest publication's state.
        costs.generation = generation;
        ingest_resource_costs(store, scope, &costs)
            .await
            .expect("costs");
    }
}
