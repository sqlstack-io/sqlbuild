use std::collections::BTreeSet;

use serde_json::Value;
use sqlbuild_orchestration::adhoc_groups::models::NamedJob;
use sqlbuild_orchestration::runs::models::PastRunResults;
use sqlbuild_orchestration::runs::models::PlannerResource;
use sqlbuild_orchestration::runs::models::RunNarrowing;
use sqlbuild_orchestration::runs::types::JobGroupBuild;
use sqlbuild_orchestration::runs::types::PastRuns;

/// A published node as the planner receives it from the control plane.
pub(super) fn resource(
    key: &str,
    deps: &[&str],
    tags: &[&str],
    folder: Option<&str>,
) -> PlannerResource {
    PlannerResource {
        key: key.into(),
        deps: deps.iter().map(|dep| (*dep).to_owned()).collect(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        folder: folder.map(str::to_owned),
        loader: None,
        own_retry: false,
    }
}

/// An expected plan in the planner's owned form, so the case compares whole results.
pub(super) fn owned_plan(
    expected: &Result<(&[&str], Value), &str>,
) -> Result<(Vec<String>, Value), String> {
    expected
        .clone()
        .map(|(keys, settings)| (keys.iter().map(|key| (*key).to_owned()).collect(), settings))
        .map_err(str::to_owned)
}

/// SQL models, a source with its loaders, Python nodes and a job, all published, indexed by the server's planner.
pub(super) fn orders_publication()
-> std::sync::Arc<dyn sqlbuild_orchestration::runs::types::PreparedPublication> {
    publication_of(orders_resources())
}

/// [`orders_publication`] with a singular audit, an audit attached to a column of `orders`, a `not_null` audit on a column of both `orders` and `customers`, and a seed.
pub(super) fn audited_orders_publication()
-> std::sync::Arc<dyn sqlbuild_orchestration::runs::types::PreparedPublication> {
    let mut resources = orders_resources();
    resources.extend([
        resource("audit:orders_match_payments", &["model:orders"], &[], None),
        resource(
            "audit:not_null_orders_id:model:orders:order_id",
            &["model:orders"],
            &[],
            None,
        ),
        resource(
            "audit:not_null:model:orders:order_id",
            &["model:orders"],
            &[],
            None,
        ),
        resource(
            "audit:not_null:model:customers:customer_id",
            &["model:customers"],
            &[],
            None,
        ),
        resource("seed:countries", &[], &[], Some("sql/seeds")),
    ]);
    publication_of(resources)
}

fn orders_resources() -> Vec<PlannerResource> {
    vec![
        resource(
            "model:stg_orders",
            &[],
            &["orders"],
            Some("sql/models/staging"),
        ),
        resource(
            "model:orders",
            &["model:stg_orders"],
            &["orders"],
            Some("sql/models/marts"),
        ),
        resource("model:customers", &[], &[], Some("sql/models/marts")),
        resource(
            "asset:partner_orders_file",
            &["model:orders"],
            &["orders"],
            Some("python/nodes/orders/partner_export"),
        ),
        resource(
            "asset:request_carrier_collection",
            &["asset:partner_orders_file"],
            &["orders"],
            Some("python/nodes/fulfillment/carrier_sync"),
        ),
        PlannerResource {
            loader: Some("raw_shipments".to_owned()),
            ..resource("source:raw_shipments", &[], &[], None)
        },
        resource(
            "model:shipments",
            &["source:raw_shipments"],
            &[],
            Some("sql/models/marts"),
        ),
        resource(
            "loader:raw_shipments",
            &["loader:stage_shipments"],
            &[],
            Some("python/nodes/loaders"),
        ),
        resource(
            "loader:stage_shipments",
            &[],
            &[],
            Some("python/nodes/loaders"),
        ),
    ]
}

/// `resources`, the `carrier_sync` job and the `carriers` job group holding it, indexed by the server's planner.
fn publication_of(
    resources: Vec<PlannerResource>,
) -> std::sync::Arc<dyn sqlbuild_orchestration::runs::types::PreparedPublication> {
    let carrier_sync =
        std::collections::BTreeSet::from(["asset:request_carrier_collection".to_owned()]);
    let jobs = sqlbuild_orchestration::runs::models::PublishedJobs {
        selections: std::collections::BTreeMap::from([
            ("carrier_sync".to_owned(), carrier_sync.clone()),
            ("carriers".to_owned(), carrier_sync),
        ]),
        groups: std::collections::BTreeMap::from([(
            "carriers".to_owned(),
            vec!["carrier_sync".to_owned()],
        )]),
        ..Default::default()
    };
    crate::adhoc::main::adhoc_planner::adhoc_planner().prepare(resources, jobs)
}

/// An expected evaluation in the owned form the planner returns.
pub(super) fn owned_evaluation(
    expected: Result<&[&str], super::test_types::ExpectedProblem>,
) -> Result<Vec<String>, Box<dagnet_server::runs::models::SelectionProblem>> {
    use dagnet_server::runs::models::SelectionLocation;
    use dagnet_server::runs::models::SelectionProblem;
    expected
        .map(|keys| keys.iter().map(|key| (*key).to_owned()).collect())
        .map_err(|(code, message, location, suggestions)| {
            Box::new(SelectionProblem {
                code: code.map(str::to_owned),
                message: message.to_owned(),
                help: None,
                location: location.map(|(field, token, start, end)| SelectionLocation {
                    field,
                    token: token.to_owned(),
                    start,
                    end,
                }),
                suggestions: suggestions
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                refused: None,
            })
        })
}

/// A pinned `nightly` job holding `selection`, with its settings.
pub(super) fn nightly_pin(selection: &[&str]) -> serde_json::Value {
    serde_json::json!({"selection": selection, "settings": {"concurrency": 1, "full_refresh": true, "vars": {"region": "north"}}})
}

/// A pinned `weekly` job holding `selection`, with its settings.
pub(super) fn weekly_pin(selection: &[&str]) -> serde_json::Value {
    serde_json::json!({"selection": selection, "settings": {"vars": {"region": "north"}, "warehouse": "REPORTS_XS"}})
}

/// A pinning case's expected keys, pinned jobs and build-wide settings, or refusal fragment, owned.
pub(super) fn expected_pins(
    expected: Result<(&[&str], serde_json::Value, serde_json::Value), &str>,
) -> Result<(Vec<String>, serde_json::Value, serde_json::Value), String> {
    expected
        .map(|(selection, jobs, build)| {
            let selection: Vec<String> = selection.iter().map(|key| (*key).to_owned()).collect();
            (selection, jobs, build)
        })
        .map_err(str::to_owned)
}

/// A past run where `stg_orders` and the end-of-build audit failed and `orders` was skipped, and one that built `orders` and ran its `not_null` audit.
pub(super) fn past_runs() -> PastRuns {
    let keys = |keys: &[&str]| {
        keys.iter()
            .map(|key| (*key).to_owned())
            .collect::<BTreeSet<String>>()
    };
    PastRuns::from([
        (
            "01a1d3b9".to_owned(),
            PastRunResults {
                run_id: uuid::Uuid::nil(),
                selected: keys(&["model:stg_orders", "model:orders", "model:customers"]),
                failed: keys(&["model:stg_orders", "audit:orders_match_payments"]),
                skipped: keys(&["model:orders"]),
                ..Default::default()
            },
        ),
        (
            "01a1d3c2".to_owned(),
            PastRunResults {
                run_id: uuid::Uuid::nil(),
                selected: keys(&["model:orders", "audit:not_null:model:orders:order_id"]),
                ..Default::default()
            },
        ),
    ])
}

/// The `reports` group of `nightly`, which builds the orders and their totals, and `weekly`, which builds the customers; a singular audit reads models of both members, and another audit is attached to `orders`.
pub(super) fn audited_reports_publication()
-> std::sync::Arc<dyn sqlbuild_orchestration::runs::types::PreparedPublication> {
    let keys = |keys: &[&str]| {
        keys.iter()
            .map(|key| (*key).to_owned())
            .collect::<BTreeSet<String>>()
    };
    let jobs = sqlbuild_orchestration::runs::models::PublishedJobs {
        selections: std::collections::BTreeMap::from([
            (
                "nightly".to_owned(),
                keys(&["model:order_totals", "model:orders"]),
            ),
            ("weekly".to_owned(), keys(&["model:customers"])),
            (
                "reports".to_owned(),
                keys(&["model:customers", "model:order_totals", "model:orders"]),
            ),
        ]),
        groups: std::collections::BTreeMap::from([(
            "reports".to_owned(),
            vec!["nightly".to_owned(), "weekly".to_owned()],
        )]),
        ..Default::default()
    };
    crate::adhoc::main::adhoc_planner::adhoc_planner().prepare(
        vec![
            resource("model:orders", &[], &[], None),
            resource("model:order_totals", &["model:orders"], &[], None),
            resource("model:customers", &[], &[], None),
            resource("audit:customers_have_orders", &[], &[], None),
            resource(
                "audit:not_null_orders_id:model:orders:order_id",
                &[],
                &[],
                None,
            ),
        ],
        jobs,
    )
}

/// The `reports` group run `01a1d3b9`, which selected every model and failed `failed`, each audit in it run by the member jobs `ran_by` names, which the run selects as the server records it.
pub(super) fn failed_reports_run(failed: &[&str], ran_by: &[(&str, &[&str])]) -> PastRuns {
    let keys = |keys: &[&str]| {
        keys.iter()
            .map(|key| (*key).to_owned())
            .collect::<BTreeSet<String>>()
    };
    PastRuns::from([(
        "01a1d3b9".to_owned(),
        PastRunResults {
            run_id: uuid::Uuid::nil(),
            selected: keys(&["model:customers", "model:order_totals", "model:orders"])
                .into_iter()
                .chain(ran_by.iter().map(|(audit, _)| (*audit).to_owned()))
                .collect(),
            failed: keys(failed),
            skipped: BTreeSet::new(),
            audit_jobs: ran_by
                .iter()
                .map(|(audit, jobs)| ((*audit).to_owned(), keys(jobs)))
                .collect(),
            ..Default::default()
        },
    )])
}

/// [`past_runs`]'s run `01a1d3b9` launched with `--vars`, `--warehouse` and `--full-refresh`, run `02b2e4c0`, which failed `customers` over an integer cursor window, read as its cursor settings, and run `04d4a6e2`, which failed a node of every kind a run verb selects with all of those settings.
pub(super) fn past_runs_with_settings() -> PastRuns {
    let mut past = past_runs();
    let every_kind: BTreeSet<String> = [
        "model:orders",
        "audit:orders_match_payments",
        "source:raw_shipments",
        "seed:countries",
    ]
    .map(str::to_owned)
    .into();
    let first = past.get_mut("01a1d3b9").expect("the past run");
    first.settings = std::collections::BTreeMap::from([
        (
            "vars".to_owned(),
            serde_json::json!({"day": 7, "region": "eu"}),
        ),
        ("warehouse".to_owned(), serde_json::json!("BIG")),
        ("full_refresh".to_owned(), serde_json::json!(true)),
    ]);
    past.insert(
        "02b2e4c0".to_owned(),
        PastRunResults {
            run_id: uuid::Uuid::from_u128(2),
            selected: BTreeSet::from(["model:customers".to_owned()]),
            failed: BTreeSet::from(["model:customers".to_owned()]),
            settings: std::collections::BTreeMap::from([
                ("start_cursor_int".to_owned(), serde_json::json!("1")),
                ("end_cursor_int".to_owned(), serde_json::json!("9")),
                ("ignore_audit_failures".to_owned(), serde_json::json!(true)),
            ]),
            ..Default::default()
        },
    );
    past.insert(
        "04d4a6e2".to_owned(),
        PastRunResults {
            run_id: uuid::Uuid::from_u128(4),
            selected: every_kind.clone(),
            failed: every_kind,
            settings: std::collections::BTreeMap::from([
                ("vars".to_owned(), serde_json::json!({"day": 7})),
                ("warehouse".to_owned(), serde_json::json!("BIG")),
                ("full_refresh".to_owned(), serde_json::json!(true)),
                ("start_cursor_int".to_owned(), serde_json::json!("1")),
                ("end_cursor_int".to_owned(), serde_json::json!("9")),
            ]),
            ..Default::default()
        },
    );
    past.insert(
        "03c3f5d1".to_owned(),
        PastRunResults {
            run_id: uuid::Uuid::from_u128(3),
            selected: BTreeSet::from(["model:customers".to_owned()]),
            failed: BTreeSet::from(["model:customers".to_owned()]),
            settings: std::collections::BTreeMap::from([
                (
                    "start_cursor_ts".to_owned(),
                    serde_json::json!("2026-01-01T00:00:00+00:00"),
                ),
                (
                    "end_cursor_ts".to_owned(),
                    serde_json::json!("2026-01-08T00:00:00+00:00"),
                ),
            ]),
            ..Default::default()
        },
    );
    past
}

/// One group split into each member with the command building it alone.
pub(crate) fn split_group(group: &str, members: &[(&str, &[&str])]) -> JobGroupBuild {
    let members = members.iter().map(|(member, argv)| {
        let argv: Vec<String> = argv.iter().map(|token| (*token).to_owned()).collect();
        ((*member).to_owned(), argv)
    });
    JobGroupBuild::Members(group.to_owned(), members.collect())
}

/// One job a build names with no group: its name, the command building it alone, its nodes, the members it waits for, and its narrowing's select and exclude when it has one.
pub(crate) type Named<'a> = (
    &'a str,
    &'a [&'a str],
    &'a [&'a str],
    &'a [&'a str],
    Option<(&'a [&'a str], &'a [&'a str])>,
);

/// Jobs a build names with no group, as the members of the ad hoc group it runs as, in the order they run.
pub(crate) fn named_jobs(jobs: &[Named<'_>]) -> JobGroupBuild {
    let texts =
        |items: &[&str]| -> Vec<String> { items.iter().map(|item| (*item).to_owned()).collect() };
    JobGroupBuild::Jobs(
        jobs.iter()
            .map(|(job, command, selection, waits, narrowing)| NamedJob {
                job: (*job).to_owned(),
                command: texts(command),
                selection: texts(selection).into_iter().collect(),
                waits: texts(waits).into_iter().collect(),
                narrowing: narrowing.map(|(select, exclude)| RunNarrowing {
                    select: texts(select),
                    exclude: texts(exclude),
                }),
            })
            .collect(),
    )
}

/// Groups built merged with other groups or nodes.
pub(crate) fn merged_groups(groups: &[&str]) -> JobGroupBuild {
    JobGroupBuild::Merged(groups.iter().map(|group| (*group).to_owned()).collect())
}
