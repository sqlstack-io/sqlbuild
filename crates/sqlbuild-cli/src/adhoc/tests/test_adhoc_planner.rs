//! The planner parses with the CLI's own table, refuses every flag outside the allowlist and resolves exact keys.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use sqlbuild_orchestration::runs::models::PlannerResource;
use sqlbuild_orchestration::runs::models::PublishedJobs;
use sqlbuild_orchestration::runs::types::PastRuns;

use crate::adhoc::main::adhoc_planner::adhoc_planner;
use crate::adhoc::tests::helpers::{owned_plan, resource};
use crate::adhoc::tests::test_types::AdhocPlanTestCase;

#[test]
fn given_ad_hoc_commands_when_planned_then_flags_follow_the_allowlist_and_selectors_resolve_exactly()
 {
    let resources = [
        resource(
            "model:orders",
            &["source:shop.raw_orders", "seed:currencies"],
            &["daily"],
            Some("sql/models/marts"),
        ),
        resource(
            "model:order_totals",
            &["model:orders"],
            &["daily"],
            Some("sql/models/marts"),
        ),
        resource("model:customers", &[], &[], Some("sql/models/staging")),
        resource("source:shop.raw_orders", &[], &[], None),
        resource("seed:currencies", &[], &[], None),
        resource("sql_test:orders_keep_amounts", &["model:orders"], &[], None),
    ];
    let jobs: PublishedJobs = PublishedJobs {
        selections: BTreeMap::from([
            (
                "nightly".to_owned(),
                BTreeSet::from(["model:orders".to_owned(), "model:order_totals".to_owned()]),
            ),
            (
                "daily_group".to_owned(),
                BTreeSet::from(["model:customers".to_owned(), "model:orders".to_owned()]),
            ),
        ]),
        ..Default::default()
    };
    let test_cases = [
        AdhocPlanTestCase {
            description: "a published job selects its published nodes",
            command: &[
                "build",
                "--select",
                "job:nightly",
                "--exclude",
                "order_totals",
            ],
            expected_plan: Ok((&["model:orders"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "a bare published group name needs no prefix",
            command: &["build", "--select", "daily_group"],
            expected_plan: Ok((&["model:customers", "model:orders"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "an unpublished job is refused",
            command: &["build", "--select", "job:weekly"],
            expected_plan: Err("unknown job name 'weekly'"),
        },
        AdhocPlanTestCase {
            description: "upstream selector reaches the source and seed it reads",
            command: &["build", "--select", "+orders"],
            expected_plan: Ok((
                &["model:orders", "seed:currencies", "source:shop.raw_orders"],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "positional selectors join --select, and --exclude removes",
            command: &[
                "build",
                "--select",
                "tag:daily",
                "-s",
                "customers",
                "--exclude",
                "order_totals",
            ],
            expected_plan: Ok((&["model:customers", "model:orders"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "no selector builds every node, as on the command line",
            command: &["build", "--fail-fast"],
            expected_plan: Ok((
                &[
                    "model:customers",
                    "model:order_totals",
                    "model:orders",
                    "seed:currencies",
                    "source:shop.raw_orders",
                ],
                json!({"fail_fast": true}),
            )),
        },
        AdhocPlanTestCase {
            description: "--changed with its counts and reach is the job setting a schedule would use",
            command: &[
                "build",
                "-s",
                "orders",
                "--changed=source_data,definition",
                "--reach",
                "all",
            ],
            expected_plan: Ok((
                &["model:orders"],
                json!({"changed": ["definition", "source_data"], "reach": "all"}),
            )),
        },
        AdhocPlanTestCase {
            description: "a bare --changed uses the project's [changes] defaults",
            command: &["build", "-s", "orders", "--changed"],
            expected_plan: Ok((&["model:orders"], json!({"changed": true}))),
        },
        AdhocPlanTestCase {
            description: "an abbreviated flag is the same flag, so it is still detected",
            command: &["build", "-s", "orders", "--full-ref"],
            expected_plan: Ok((&["model:orders"], json!({"full_refresh": true}))),
        },
        AdhocPlanTestCase {
            description: "store-false flags and gated flags become settings by destination",
            command: &[
                "build",
                "-s",
                "customers",
                "--no-tests",
                "--no-load",
                "--warehouse",
                "BUILD_XS",
                "--concurrency",
                "4",
            ],
            expected_plan: Ok((
                &["model:customers"],
                json!({"concurrency": 4, "load_sources": false, "run_tests": false, "warehouse": "BUILD_XS"}),
            )),
        },
        AdhocPlanTestCase {
            description: "cursor flags pass through for the server to gate",
            command: &[
                "build",
                "-s",
                "customers",
                "--start-cursor-int",
                "1",
                "--end-cursor-int",
                "9",
            ],
            expected_plan: Ok((
                &["model:customers"],
                json!({"end_cursor_int": "9", "start_cursor_int": "1"}),
            )),
        },
        AdhocPlanTestCase {
            description: "path selectors use the published folder",
            command: &["build", "-s", "path:sql/models/staging"],
            expected_plan: Ok((&["model:customers"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "variables become a JSON object setting, as a job's",
            command: &[
                "build",
                "-s",
                "customers",
                "--vars",
                "{\"day\": 1, \"region\": \"eu\"}",
            ],
            expected_plan: Ok((
                &["model:customers"],
                json!({"vars": {"day": 1, "region": "eu"}}),
            )),
        },
        AdhocPlanTestCase {
            description: "empty variables are no variables",
            command: &["build", "-s", "customers", "--vars", "{}"],
            expected_plan: Ok((&["model:customers"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "variables must be an object",
            command: &["build", "--vars", "[1]"],
            expected_plan: Err("--vars must be a JSON object"),
        },
        AdhocPlanTestCase {
            description: "variables must be JSON",
            command: &["build", "--vars", "{day: 1}"],
            expected_plan: Err("--vars must be valid JSON"),
        },
        AdhocPlanTestCase {
            description: "--vars KEY=VALUE reads VALUE as JSON when it parses and as text otherwise",
            command: &[
                "build",
                "-s",
                "customers",
                "--vars",
                "day=1",
                "--vars=region=eu",
            ],
            expected_plan: Ok((
                &["model:customers"],
                json!({"vars": {"day": 1, "region": "eu"}}),
            )),
        },
        AdhocPlanTestCase {
            description: "repeated --vars merge key by key, a later value winning",
            command: &[
                "build",
                "-s",
                "customers",
                "--vars",
                "day=\"7\"",
                "--vars",
                "{\"day\": 1, \"region\": \"eu\"}",
                "--vars",
                "tags=[\"a\", \"b\"]",
                "--vars",
                "region=apac",
            ],
            expected_plan: Ok((
                &["model:customers"],
                json!({"vars": {"day": 1, "region": "apac", "tags": ["a", "b"]}}),
            )),
        },
        AdhocPlanTestCase {
            description: "a lone --vars object after a space is still read as JSON",
            command: &[
                "build",
                "-s",
                "customers",
                "--vars",
                " {\"filter\": \"a=b\"}",
            ],
            expected_plan: Ok((&["model:customers"], json!({"vars": {"filter": "a=b"}}))),
        },
        AdhocPlanTestCase {
            description: "a last --vars with no value says so",
            command: &["build", "--vars", "day=1", "--vars"],
            expected_plan: Err("argument --vars: expected one argument"),
        },
        AdhocPlanTestCase {
            description: "a --vars value of neither form names both",
            command: &["build", "--vars", "{\"day\": 1}", "--vars", "day"],
            expected_plan: Err("--vars must be a JSON object or KEY=VALUE"),
        },
        AdhocPlanTestCase {
            description: "--vars JSON split at a space says so",
            command: &["build", "--vars", "{\"day\":", "1}"],
            expected_plan: Err("split at a space inside the --vars JSON"),
        },
        AdhocPlanTestCase {
            description: "a selector file is refused",
            command: &["build", "--select-file", "selection.txt"],
            expected_plan: Err("--select-file is not available"),
        },
        AdhocPlanTestCase {
            description: "--load becomes a setting for the server to gate",
            command: &["build", "-s", "customers", "--load"],
            expected_plan: Ok((&["model:customers"], json!({"load_sources": true}))),
        },
        AdhocPlanTestCase {
            description: "--reload becomes a setting for the server to gate",
            command: &["build", "-s", "customers", "--reload"],
            expected_plan: Ok((&["model:customers"], json!({"reload": true}))),
        },
        AdhocPlanTestCase {
            description: "another target is refused",
            command: &["build", "--target", "production"],
            expected_plan: Err("--target is not available"),
        },
        AdhocPlanTestCase {
            description: "debug output would print executed SQL",
            command: &["build", "--debug"],
            expected_plan: Err("--debug is not available"),
        },
        AdhocPlanTestCase {
            description: "deferral reads another target",
            command: &["build", "--defer-to", "production"],
            expected_plan: Err("--defer-to is not available"),
        },
        AdhocPlanTestCase {
            description: "a missing migration origin can lose data",
            command: &["build", "--allow-missing-migration-origin"],
            expected_plan: Err("--allow-missing-migration-origin is not available"),
        },
        AdhocPlanTestCase {
            description: "an unknown flag fails the CLI's own parse",
            command: &["build", "--everything"],
            expected_plan: Err("unrecognized arguments: --everything"),
        },
        AdhocPlanTestCase {
            description: "concurrency must be positive",
            command: &["build", "--concurrency", "0"],
            expected_plan: Err("--concurrency must be >= 1"),
        },
        AdhocPlanTestCase {
            description: "the build parser's own cursor rules still apply",
            command: &["build", "--start-cursor", "1", "--start-cursor-int", "1"],
            expected_plan: Err("cannot be combined with the -ts or -int cursor flags"),
        },
        AdhocPlanTestCase {
            description: "an unknown name is the CLI's selector error",
            command: &["build", "-s", "returns"],
            expected_plan: Err("returns"),
        },
        AdhocPlanTestCase {
            description: "a load needs managed sources",
            command: &["load"],
            expected_plan: Err("the selectors match no managed sources"),
        },
        AdhocPlanTestCase {
            description: "commands that are not runs are refused",
            command: &["server"],
            expected_plan: Err("sqb server is not available as an ad-hoc run"),
        },
        AdhocPlanTestCase {
            description: "other verbs plan with their own parser",
            command: &["test", "-s", "orders", "--case", "happy_path"],
            expected_plan: Ok((&["model:orders"], json!({"case": "happy_path"}))),
        },
        AdhocPlanTestCase {
            description: "test: selects one unit test",
            command: &["test", "--select", "test:orders_keep_amounts"],
            expected_plan: Ok((&["sql_test:orders_keep_amounts"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "a unit test's bare name selects it, as on the command line",
            command: &["test", "--select", "orders_keep_amounts"],
            expected_plan: Ok((&["sql_test:orders_keep_amounts"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "build selects a model and a unit test together",
            command: &["build", "--select", "customers", "test:orders_keep_amounts"],
            expected_plan: Ok((
                &["model:customers", "sql_test:orders_keep_amounts"],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "excluding a unit test is refused, since a run freezes only what it selects",
            command: &[
                "test",
                "--select",
                "orders",
                "--exclude",
                "test:orders_keep_amounts",
            ],
            expected_plan: Err("an ad-hoc run cannot exclude unit tests"),
        },
        AdhocPlanTestCase {
            description: "audit refuses unit-test selectors as the command line does",
            command: &["audit", "--select", "test:orders_keep_amounts"],
            expected_plan: Err("selects a unit test"),
        },
        AdhocPlanTestCase {
            description: "audit settings come from the audit parser",
            command: &["audit", "-s", "orders", "--concurrency", "2"],
            expected_plan: Ok((&["model:orders"], json!({"concurrency": 2}))),
        },
        AdhocPlanTestCase {
            description: "seed runs only the seeds its selectors reach",
            command: &["seed", "--select", "+orders"],
            expected_plan: Ok((&["seed:currencies"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "seed refuses a selection without seeds, which would run nothing",
            command: &["seed", "--select", "orders"],
            expected_plan: Err("the selectors match no seeds"),
        },
        AdhocPlanTestCase {
            description: "freshness observes every source upstream of a selected model",
            command: &[
                "freshness",
                "--select",
                "order_totals",
                "--state",
                "--fail-on-stale",
            ],
            expected_plan: Ok((
                &["source:shop.raw_orders"],
                json!({"fail_on_stale": true, "state": true}),
            )),
        },
        AdhocPlanTestCase {
            description: "freshness excludes the sources an excluded model reads",
            command: &["freshness", "--exclude", "orders"],
            expected_plan: Err("no sources are selected or upstream of the selection"),
        },
        AdhocPlanTestCase {
            description: "clone copies the models, seeds and sources its selectors reach",
            command: &["clone", "--from", "prod", "--select", "+order_totals"],
            expected_plan: Ok((
                &[
                    "model:order_totals",
                    "model:orders",
                    "seed:currencies",
                    "source:shop.raw_orders",
                ],
                json!({"from_target": "prod"}),
            )),
        },
        AdhocPlanTestCase {
            description: "clone keeps a hard copy",
            command: &[
                "clone",
                "--from",
                "prod",
                "--hard-copy",
                "--select",
                "orders",
            ],
            expected_plan: Ok((
                &["model:orders"],
                json!({"from_target": "prod", "hard_copy": true}),
            )),
        },
        AdhocPlanTestCase {
            description: "clone needs the target to copy from",
            command: &["clone", "--select", "orders"],
            expected_plan: Err("the following arguments are required: --from"),
        },
        AdhocPlanTestCase {
            description: "clone refuses an empty origin",
            command: &["clone", "--from", "", "--select", "orders"],
            expected_plan: Err("--from must name the target to copy from"),
        },
        AdhocPlanTestCase {
            description: "clone refuses another destination",
            command: &[
                "clone", "--from", "prod", "--to", "uat", "--select", "orders",
            ],
            expected_plan: Err(
                "--to is not available for ad-hoc runs: the run's target is the one you are viewing",
            ),
        },
        AdhocPlanTestCase {
            description: "janitor selects nothing and approves its own plan",
            command: &["janitor", "--retention-days", "3"],
            expected_plan: Ok((&[], json!({"auto_approve": true, "retention_days": 3}))),
        },
        AdhocPlanTestCase {
            description: "janitor refuses previewing as another target by its own flag",
            command: &["janitor", "--as", "prod"],
            expected_plan: Err(
                "--as is not available for ad-hoc runs: the run's target is the one you are viewing",
            ),
        },
        AdhocPlanTestCase {
            description: "janitor refuses dropping a live old-name view early",
            command: &["janitor", "--drop-old-name-view", "prod.revenue"],
            expected_plan: Err("--drop-old-name-view is not available for ad-hoc runs"),
        },
    ];
    let publication = adhoc_planner().prepare(resources.to_vec(), jobs);
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = publication
            .plan(&command, &PastRuns::new())
            .map(|plan| {
                (
                    plan.selection.into_iter().collect::<Vec<String>>(),
                    json!(plan.settings),
                )
            })
            .map_err(|error| {
                test_case
                    .expected_plan
                    .as_ref()
                    .err()
                    .filter(|fragment| error.contains(**fragment))
                    .map_or(error.clone(), |fragment| (*fragment).to_owned())
            });
        assert_eq!(
            actual,
            owned_plan(&test_case.expected_plan),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_published_python_nodes_when_planned_then_selectors_resolve_as_on_the_command_line() {
    let resources = [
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
    ];
    let jobs: PublishedJobs = PublishedJobs {
        selections: BTreeMap::from([(
            "carrier_sync".to_owned(),
            BTreeSet::from(["asset:request_carrier_collection".to_owned()]),
        )]),
        ..Default::default()
    };
    let test_cases = [
        AdhocPlanTestCase {
            description: "a published job selects its Python nodes",
            command: &["build", "--select", "job:carrier_sync"],
            expected_plan: Ok((&["asset:request_carrier_collection"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "upstream of a published job crosses its Python node's dependencies",
            command: &["build", "--select", "+job:carrier_sync"],
            expected_plan: Ok((
                &[
                    "asset:partner_orders_file",
                    "asset:request_carrier_collection",
                    "model:orders",
                    "model:stg_orders",
                ],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "typed selectors select the Python nodes",
            command: &[
                "build",
                "--select",
                "asset:request_carrier_collection",
                "asset:partner_orders_file",
            ],
            expected_plan: Ok((
                &[
                    "asset:partner_orders_file",
                    "asset:request_carrier_collection",
                ],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "an asset runs without the Python node it depends on, as on the command line",
            command: &["build", "--select", "asset:request_carrier_collection"],
            expected_plan: Ok((&["asset:request_carrier_collection"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "a python folder selects the nodes under it",
            command: &["build", "--select", "python/nodes/orders"],
            expected_plan: Ok((&["asset:partner_orders_file"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "a tag shared by models and Python nodes selects both",
            command: &["build", "--select", "tag:orders"],
            expected_plan: Ok((
                &[
                    "asset:partner_orders_file",
                    "asset:request_carrier_collection",
                    "model:orders",
                    "model:stg_orders",
                ],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "upstream of an asset crosses its Python and SQL dependencies",
            command: &["build", "--select", "+asset:request_carrier_collection"],
            expected_plan: Ok((
                &[
                    "asset:partner_orders_file",
                    "asset:request_carrier_collection",
                    "model:orders",
                    "model:stg_orders",
                ],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "downstream of a model reaches the Python nodes that read it",
            command: &["build", "--select", "orders+", "--exclude", "stg_orders"],
            expected_plan: Ok((
                &[
                    "asset:partner_orders_file",
                    "asset:request_carrier_collection",
                    "model:orders",
                ],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "upstream of a model runs its source's loader chain as the sources they write",
            command: &["build", "--select", "+shipments"],
            expected_plan: Ok((
                &[
                    "model:shipments",
                    "source:raw_shipments",
                    "source:stage_shipments",
                ],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "an intermediate loader runs as the source it writes",
            command: &["build", "--select", "loader:stage_shipments"],
            expected_plan: Ok((&["source:stage_shipments"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "a load without selectors runs every managed source as a build without tests or audits",
            command: &["load"],
            expected_plan: Ok((
                &["source:raw_shipments", "source:stage_shipments"],
                json!({"load_sources": true, "run_audits": false, "run_tests": false}),
            )),
        },
        AdhocPlanTestCase {
            description: "a load selects a source by name and leaves the models that read it",
            command: &[
                "load",
                "--select",
                "raw_shipments",
                "+shipments",
                "--reload",
                "--vars",
                "{\"day\": 1}",
            ],
            expected_plan: Ok((
                &["source:raw_shipments", "source:stage_shipments"],
                json!({"reload": true, "run_audits": false, "run_tests": false, "vars": {"day": 1}}),
            )),
        },
        AdhocPlanTestCase {
            description: "test selects only the SQL nodes a tag shared with Python nodes matches",
            command: &["test", "--select", "tag:orders"],
            expected_plan: Ok((&["model:orders", "model:stg_orders"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "test downstream of a model stops at the Python nodes that read it",
            command: &["test", "--select", "orders+", "--exclude", "stg_orders"],
            expected_plan: Ok((&["model:orders"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "a build without Python nodes selects only the SQL nodes a shared tag matches",
            command: &["build", "--no-python", "--select", "tag:orders"],
            expected_plan: Ok((
                &["model:orders", "model:stg_orders"],
                json!({"include_python": false}),
            )),
        },
        AdhocPlanTestCase {
            description: "test of a job with only Python nodes has nothing to test",
            command: &["test", "--select", "job:carrier_sync"],
            expected_plan: Err("the selectors match no nodes in the current publication"),
        },
    ];
    let publication = adhoc_planner().prepare(resources.to_vec(), jobs);
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = publication
            .plan(&command, &PastRuns::new())
            .map(|plan| {
                (
                    plan.selection.into_iter().collect::<Vec<String>>(),
                    json!(plan.settings),
                )
            })
            .map_err(|error| {
                test_case
                    .expected_plan
                    .as_ref()
                    .err()
                    .filter(|fragment| error.contains(**fragment))
                    .map_or(error.clone(), |fragment| (*fragment).to_owned())
            });
        assert_eq!(
            actual,
            owned_plan(&test_case.expected_plan),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_published_load_with_depends_on_when_planned_then_it_runs_after_its_asset_and_model() {
    let resources = [
        resource("model:prep", &[], &[], Some("sql/models")),
        resource(
            "asset:export_orders",
            &[],
            &[],
            Some("python/nodes/export_orders"),
        ),
        resource(
            "load:shop",
            &["model:prep", "asset:export_orders"],
            &[],
            None,
        ),
        resource("source:shop__orders", &["load:shop"], &[], None),
        resource(
            "model:order_names",
            &["source:shop__orders"],
            &[],
            Some("sql/models"),
        ),
    ];
    let test_cases = [
        AdhocPlanTestCase {
            description: "a load alone leaves what it runs after out",
            command: &["build", "--select", "load:shop"],
            expected_plan: Ok((&["load:shop"], json!({}))),
        },
        AdhocPlanTestCase {
            description: "upstream of a load adds its asset and model",
            command: &["build", "--select", "+load:shop"],
            expected_plan: Ok((
                &["asset:export_orders", "load:shop", "model:prep"],
                json!({}),
            )),
        },
        AdhocPlanTestCase {
            description: "downstream of the asset reaches the load and what reads it",
            command: &["build", "--select", "asset:export_orders+"],
            expected_plan: Ok((
                &[
                    "asset:export_orders",
                    "load:shop",
                    "model:order_names",
                    "source:shop__orders",
                ],
                json!({}),
            )),
        },
    ];
    let publication = adhoc_planner().prepare(resources.to_vec(), PublishedJobs::default());
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = publication
            .plan(&command, &PastRuns::new())
            .map(|plan| {
                (
                    plan.selection.into_iter().collect::<Vec<String>>(),
                    json!(plan.settings),
                )
            })
            .map_err(|error| error.clone());
        assert_eq!(
            actual,
            owned_plan(&test_case.expected_plan),
            "{}",
            test_case.description
        );
    }
}
