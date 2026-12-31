use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use crate::assembly::project::types::ObjectKey;
use crate::graph::main::attach_jobs::attach_jobs;
use crate::graph::main::build_project_graph::build_project_graph;
use crate::graph::main::resolve_selector_tokens::resolve_selector_tokens;
use crate::graph::models::{GraphResource, JobSelection, ProjectGraph};
use crate::job_settings::_helpers::node_job_settings::node_job_settings;
use crate::job_settings::_helpers::node_values::node_values;
use crate::job_settings::constants::JOB_SETTINGS;
use crate::job_settings::errors::NodeJobSettingsError;
use crate::job_settings::main::frozen_given_settings::frozen_given_settings;
use crate::job_settings::main::given_setting_names::given_setting_names;
use crate::job_settings::main::resolve_job_settings::resolve_job_settings;
use crate::job_settings::models::{
    DeclaredRun, JobRetry, JobSettingSpec, NodeConsumer, NodeJobSettings, PythonNodeJobs,
    SettingScope,
};

fn key(kind: &str, name: &str) -> ObjectKey {
    (kind.to_owned(), name.to_owned())
}

fn texts(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Staged orders feed orders and refunds; customers stands alone.
fn graph() -> ProjectGraph {
    let model = |name: &str, deps: &[&str]| GraphResource {
        key: key("model", name),
        deps: deps.iter().map(|dep| key("model", dep)).collect(),
        tags: Vec::new(),
        folder: None,
    };
    build_project_graph(&[
        model("stg_orders", &[]),
        model("orders", &["stg_orders"]),
        model("refunds", &["stg_orders"]),
        model("customers", &[]),
    ])
}

/// Jobs over the graph with their settings, and a group of two of them.
pub(super) fn declared() -> BTreeMap<String, DeclaredRun> {
    let job = |settings: Json, retry: Option<JobRetry>| DeclaredRun::Job {
        settings: settings
            .as_object()
            .map(|object| object.clone().into_iter().collect())
            .unwrap_or_default(),
        retry,
        file: None,
    };
    BTreeMap::from([
        (
            "orders_job".to_owned(),
            job(
                json!({"concurrency": 2, "run_tests": false, "full_refresh": true}),
                None,
            ),
        ),
        (
            "refunds_job".to_owned(),
            job(json!({"concurrency": 4}), None),
        ),
        (
            "staging_job".to_owned(),
            job(json!({"run_tests": true}), None),
        ),
        (
            "quiet_job".to_owned(),
            job(json!({"run_tests": false}), None),
        ),
        (
            "crm_job".to_owned(),
            job(json!({"vars": {"region": "eu"}}), None),
        ),
        (
            "crm_us_job".to_owned(),
            job(json!({"vars": {"region": "us"}}), None),
        ),
        (
            "retried_job".to_owned(),
            job(
                json!({}),
                Some(JobRetry {
                    attempts: 3,
                    delay_seconds: 60,
                }),
            ),
        ),
        (
            "retried_fast_job".to_owned(),
            job(
                json!({}),
                Some(JobRetry {
                    attempts: 2,
                    delay_seconds: 0,
                }),
            ),
        ),
        (
            "broken_job".to_owned(),
            job(json!({"full_refresh": true}), None),
        ),
        (
            "orders_wh_job".to_owned(),
            job(
                json!({"warehouse": "ORDERS_WH", "run_tests": false}),
                Some(JobRetry {
                    attempts: 2,
                    delay_seconds: 0,
                }),
            ),
        ),
        (
            "refunds_wh_job".to_owned(),
            job(json!({"warehouse": "REFUNDS_WH"}), None),
        ),
        (
            "daily_group".to_owned(),
            DeclaredRun::JobGroup {
                members: texts(&["orders_job", "refunds_job"]),
            },
        ),
    ])
}

fn selections() -> BTreeMap<String, JobSelection> {
    let job = |select: &[&str]| JobSelection::Job {
        select: texts(select),
        exclude: Vec::new(),
        written: None,
        file: None,
    };
    BTreeMap::from([
        ("orders_job".to_owned(), job(&["+orders"])),
        ("refunds_job".to_owned(), job(&["+refunds"])),
        ("staging_job".to_owned(), job(&["stg_orders"])),
        ("quiet_job".to_owned(), job(&["stg_orders"])),
        ("crm_job".to_owned(), job(&["customers"])),
        ("crm_us_job".to_owned(), job(&["customers"])),
        ("retried_job".to_owned(), job(&["stg_orders"])),
        ("retried_fast_job".to_owned(), job(&["stg_orders"])),
        ("broken_job".to_owned(), job(&["missing_model"])),
        ("orders_wh_job".to_owned(), job(&["+orders"])),
        ("refunds_wh_job".to_owned(), job(&["+refunds"])),
        (
            "daily_group".to_owned(),
            JobSelection::JobGroup {
                members: texts(&["orders_job", "refunds_job"]),
            },
        ),
    ])
}

/// The graph with the jobs attached, as a command that names a job resolves it.
pub(super) fn graph_with_jobs() -> ProjectGraph {
    attach_jobs(graph(), selections())
}

pub(super) fn strings(values: &[&str]) -> Vec<String> {
    texts(values)
}

/// What selecting `select` minus `exclude` gives each node of the graph's jobs.
pub(super) fn resolved_settings(
    select: &[&str],
    exclude: &[&str],
) -> Result<NodeJobSettings, NodeJobSettingsError> {
    settings_over((graph_with_jobs(), declared()), select, exclude)
}

/// Seed `countries` feeds `stg_orders`, which feeds `orders`; UDF `parse_ts` feeds `orders` and `refunds`.
fn function_graph() -> ProjectGraph {
    let resource = |kind: &str, name: &str, deps: &[(&str, &str)]| GraphResource {
        key: key(kind, name),
        deps: deps.iter().map(|(kind, name)| key(kind, name)).collect(),
        tags: Vec::new(),
        folder: None,
    };
    build_project_graph(&[
        resource("seed", "countries", &[]),
        resource("udf", "parse_ts", &[]),
        resource("model", "stg_orders", &[("seed", "countries")]),
        resource(
            "model",
            "orders",
            &[("model", "stg_orders"), ("udf", "parse_ts")],
        ),
        resource("model", "refunds", &[("udf", "parse_ts")]),
    ])
}

/// Jobs over [`function_graph`], each with its selectors and settings.
fn function_jobs() -> [(&'static str, &'static [&'static str], Json); 9] {
    [
        // A frozen run of a job written as `orders`, whose node names include the UDF it needs.
        (
            "orders_frozen",
            &["orders", "parse_ts"],
            json!({"warehouse": "LARGE"}),
        ),
        (
            "orders_medium",
            &["+orders"],
            json!({"warehouse": "MEDIUM"}),
        ),
        (
            "refunds_large",
            &["+refunds"],
            json!({"warehouse": "LARGE"}),
        ),
        (
            "parse_medium",
            &["kind:function"],
            json!({"warehouse": "MEDIUM"}),
        ),
        ("parse_large", &["parse_ts"], json!({"warehouse": "LARGE"})),
        (
            "orders_refresh",
            &["+orders"],
            json!({"full_refresh": true}),
        ),
        (
            "stg_medium",
            &["stg_orders"],
            json!({"warehouse": "MEDIUM"}),
        ),
        ("stg_large", &["stg_orders"], json!({"warehouse": "LARGE"})),
        ("orders_large", &["orders"], json!({"warehouse": "LARGE"})),
    ]
}

/// What selecting `select` gives each node of [`function_graph`]'s jobs; `orders_frozen` was written as `orders`.
pub(super) fn function_settings(select: &[&str]) -> Result<NodeJobSettings, NodeJobSettingsError> {
    let jobs = function_jobs();
    let selections: BTreeMap<String, JobSelection> = jobs
        .iter()
        .map(|(name, select, _)| {
            let written = (*name == "orders_frozen").then(|| (texts(&["orders"]), Vec::new()));
            let selection = JobSelection::Job {
                select: texts(select),
                exclude: Vec::new(),
                written,
                file: None,
            };
            ((*name).to_owned(), selection)
        })
        .collect();
    let declared: BTreeMap<String, DeclaredRun> = jobs
        .into_iter()
        .map(|(name, _, settings)| {
            let run = DeclaredRun::Job {
                settings: settings
                    .as_object()
                    .map(|object| object.clone().into_iter().collect())
                    .unwrap_or_default(),
                retry: None,
                file: None,
            };
            (name.to_owned(), run)
        })
        .collect();
    settings_over(
        (attach_jobs(function_graph(), selections), declared),
        select,
        &[],
    )
}

/// What selecting `select` minus `exclude` gives each node of `graph`'s `declared` jobs.
fn settings_over(
    (graph, declared): (ProjectGraph, BTreeMap<String, DeclaredRun>),
    select: &[&str],
    exclude: &[&str],
) -> Result<NodeJobSettings, NodeJobSettingsError> {
    let token_nodes = |token: &str, exclude: &[String]| {
        let excluded: BTreeSet<ObjectKey> = resolve_selector_tokens(&graph, exclude)?
            .into_iter()
            .collect();
        let selected = resolve_selector_tokens(&graph, &[token.to_owned()])?;
        Ok(selected
            .into_iter()
            .filter(|key| !excluded.contains(key))
            .collect())
    };
    node_job_settings(
        &graph,
        (&texts(select), &texts(exclude)),
        (&declared, &PythonNodeJobs::default()),
        &token_nodes,
    )
}

/// Jobs `a_job`, `b_job` and `c_job` setting `name` to each of `values`, unset where `None`.
pub(super) fn jobs_setting(name: &str, values: [Option<Json>; 3]) -> BTreeMap<String, DeclaredRun> {
    ["a_job", "b_job", "c_job"]
        .into_iter()
        .zip(values)
        .map(|(job, value)| {
            let settings: BTreeMap<String, Json> = value
                .map(|value| (name.to_owned(), value))
                .into_iter()
                .collect();
            (
                job.to_owned(),
                DeclaredRun::Job {
                    settings,
                    retry: None,
                    file: None,
                },
            )
        })
        .collect()
}

/// The `job:` selectors of `jobs`.
pub(super) fn job_selectors(jobs: &[&str]) -> Vec<String> {
    jobs.iter().map(|job| format!("job:{job}")).collect()
}

/// Whether naming `named`, `given` on the command line, conflicts on `name`, and the build takes it.
pub(super) fn resolves_build_wide(name: &str, named: &[&str], given: &[&str]) -> (bool, bool) {
    let declared = jobs_setting(name, [Some(json!("first")), Some(json!("second")), None]);
    let given: BTreeSet<String> = given.iter().map(|setting| (*setting).to_owned()).collect();
    resolve_job_settings(declared, (&job_selectors(named), &given), None)
        .map_or((true, false), |resolved| {
            (false, resolved.build.contains_key(name))
        })
}

/// The `vars` a build naming `named` takes when `--vars` gives `vars`, or its conflict's message.
pub(super) fn given_vars_build(named: &[&str], vars: Json) -> Result<Option<Json>, String> {
    let given: BTreeSet<String> = given_setting_names(&BTreeMap::from([("vars".to_owned(), vars)]));
    vars_build(named, &given)
}

/// The `vars` a frozen build of `a_job` with `--vars amount=3` applies, the server having frozen `job_settings`.
pub(super) fn frozen_vars_build(job_settings: Json) -> Result<Option<Json>, String> {
    let settings: BTreeMap<String, Json> =
        BTreeMap::from([("vars".to_owned(), json!({"amount": "3"}))]);
    let frozen: BTreeMap<String, Json> = serde_json::from_value(job_settings).unwrap_or_default();
    vars_build(&["a_job"], &frozen_given_settings(&settings, &frozen))
}

/// The `vars` a build naming `named` takes with `given`; `a_job`, `b_job` and `c_job` set `amount` and `region`, `d_job` sets no variables and `e_job` sets `vars = {}`.
fn vars_build(named: &[&str], given: &BTreeSet<String>) -> Result<Option<Json>, String> {
    let mut declared: BTreeMap<String, DeclaredRun> = jobs_setting(
        "vars",
        [
            Some(json!({"amount": "5", "region": "north"})),
            Some(json!({"amount": "9", "region": "north"})),
            Some(json!({"amount": "9", "region": "south"})),
        ],
    );
    let job = |settings: BTreeMap<String, Json>| DeclaredRun::Job {
        settings,
        retry: None,
        file: None,
    };
    declared.insert("d_job".to_owned(), job(BTreeMap::new()));
    declared.insert(
        "e_job".to_owned(),
        job(BTreeMap::from([("vars".to_owned(), json!({}))])),
    );
    resolve_job_settings(declared, (&job_selectors(named), given), None)
        .map(|resolved| resolved.build.get("vars").cloned())
        .map_err(conflict_message)
}

/// A conflict's message; the `job:` selectors here always resolve.
fn conflict_message(error: NodeJobSettingsError) -> String {
    let NodeJobSettingsError::Conflict(conflict) = error else {
        panic!("job: selectors of declared jobs failed to resolve");
    };
    conflict.message
}

/// Whether `a_job` and `b_job` giving one model `first` and `second` for `name` conflict.
pub(super) fn conflicts_on_a_node(name: &str) -> bool {
    let declared = jobs_setting(name, [Some(json!("first")), Some(json!("second")), None]);
    let model: ObjectKey = key("model", "orders");
    node_values(
        &model,
        &["a_job".to_owned(), "b_job".to_owned()],
        &declared,
        false,
    )
    .is_err()
}

/// The whole-run value of `name` when `a_job` and `b_job` set it to `values`.
pub(super) fn whole_run_value(name: &str, values: [Option<Json>; 3]) -> Option<Json> {
    let declared = jobs_setting(name, values);
    resolve_job_settings(
        declared,
        (&job_selectors(&["a_job", "b_job"]), &BTreeSet::new()),
        None,
    )
    .ok()
    .and_then(|resolved| resolved.whole_run.get(name).cloned())
}

/// Node settings without a consumer, other settings with one, and consumers named twice.
pub(super) fn consumer_faults() -> (Vec<&'static str>, Vec<&'static str>, usize) {
    let node = |spec: &&JobSettingSpec| spec.scope == SettingScope::Node;
    let unconsumed: Vec<&str> = JOB_SETTINGS
        .iter()
        .filter(node)
        .filter(|spec| spec.consumer.is_none())
        .map(|spec| spec.name)
        .collect();
    let consumed_others: Vec<&str> = JOB_SETTINGS
        .iter()
        .filter(|spec| spec.scope != SettingScope::Node && spec.consumer.is_some())
        .map(|spec| spec.name)
        .collect();
    let consumers: Vec<NodeConsumer> = JOB_SETTINGS
        .iter()
        .filter_map(|spec| spec.consumer)
        .collect();
    let distinct: BTreeSet<NodeConsumer> = consumers.iter().copied().collect();
    (
        unconsumed,
        consumed_others,
        consumers.len() - distinct.len(),
    )
}
