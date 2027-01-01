use crate::project::main::load_changes_config::load_changes_config;
use crate::project::main::load_control_config::load_control_config;
use crate::project::main::load_dynamic_config::load_dynamic_config;
use crate::project::main::load_git_config::load_git_config;
use crate::project::main::load_job_concurrency_limits::load_job_concurrency_limits;
use crate::project::main::load_review_config::load_review_config;
use crate::project::models::ConfigFile;
use crate::project::models::{ChangesConfig, ControlConfig, DynamicConfig, ReviewConfig};
use crate::project::tests::helpers::{
    failure_at, first_failure, first_refusal, folder_project, project_directory,
};
use crate::project::tests::test_types::{
    ChangesConfigTestCase, ControlConfigTestCase, DynamicConfigErrorTestCase,
    DynamicConfigTestCase, EnvFileConfigErrorTestCase, FolderFailureTestCase, GitBaseRefTestCase,
    JobConcurrencyLimitsErrorTestCase, JobConcurrencyLimitsTestCase, ProjectAcceptedTestCase,
    ProjectFailureTestCase, ReviewConfigErrorTestCase, ReviewConfigTestCase, TargetControlTestCase,
};

const PROJECT: &str = "name = 'orders'\nadapter = 'duckdb'\n";

#[test]
fn given_project_files_when_loading_then_rejections_match_python_loader() {
    let test_cases = [
        ProjectFailureTestCase {
            description: "a valid project and local file load",
            project: "name = 'orders'\nadapter = 'duckdb'\n[settings]\nconcurrency = 4\n\
                      [targets.dev]\nschema = 'analytics'\n[event_sinks.lifecycle]\nshutdown_timeout = '10m'\n",
            local: "target = 'dev'\n[settings]\nconcurrency = 2\n",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "the rules engine's, formatter's and skills' own sections load at the top level",
            project: "name = 'orders'\nadapter = 'duckdb'\nenv_file = ''\nextra_paths = []\n\
                      [rules]\nselect = []\n[format]\nline_width = 100\n[skills]\nauto_update = false\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "an unknown top-level key is refused by name, like an unknown settings key",
            project: "name = 'orders'\nadapter = 'duckdb'\nrequire_sqlbuild_version = '>=999.0.0'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 3),
                "the top level contains unknown key(s): require_sqlbuild_version. Allowed keys: \
                 adapter, changes, config_dir, connection, connections, constants, control, cost, cursors, dbt, \
                 default_target, defaults, diff, dynamic, env_file, event_sinks, extra_paths, format, \
                 git, janitor, job_concurrency_limits, materialization_defaults, microbatches, migrations, \
                 name, path_defaults, recall, references, review, rules, scenario, scopes, semantic, settings, \
                 skills, snapshots, targets, testing, vars",
                Some("remove the key; see the reference for supported keys"),
            ),
        },
        ProjectFailureTestCase {
            description: "a misspelt top-level key suggests the nearest one",
            project: "name = 'orders'\nadapter = 'duckdb'\ndefault_targt = 'dev'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 3),
                "the top level contains unknown key(s): default_targt. Allowed keys: \
                 adapter, changes, config_dir, connection, connections, constants, control, cost, cursors, dbt, \
                 default_target, defaults, diff, dynamic, env_file, event_sinks, extra_paths, format, \
                 git, janitor, job_concurrency_limits, materialization_defaults, microbatches, migrations, \
                 name, path_defaults, recall, references, review, rules, scenario, scopes, semantic, settings, \
                 skills, snapshots, targets, testing, vars",
                Some("did you mean 'default_target'?"),
            ),
        },
        ProjectFailureTestCase {
            description: "cancel_grace takes a fixed duration in settings and a target's limits",
            project: "name = 'orders'\nadapter = 'duckdb'\n[settings]\ncancel_grace = '2m'\n\
                      [targets.dev.execution_limits]\ncancel_grace = '30s'\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "a zero cancel_grace is refused",
            project: "name = 'orders'\nadapter = 'duckdb'\n[settings]\ncancel_grace = '0s'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "settings.cancel_grace must be a positive fixed duration such as '60s' or '5m'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a target's calendar cancel_grace is refused in the local file",
            project: PROJECT,
            local: "[targets.dev.execution_limits]\ncancel_grace = '1 month'\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "targets.dev.execution_limits.cancel_grace must be a positive fixed duration \
                 such as '60s' or '5m'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a test timeout that is neither a duration nor disabled is refused",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev.execution_limits]\n\
                      test_timeout = 'soon'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "targets.dev.execution_limits.test_timeout must be a positive fixed duration such \
                 as '30s' or '10m', or 'disabled'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a blank catalog connection is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev]\ncatalog_connection = ' '\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "Expected 'catalog_connection' to be a non-empty string when provided",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a catalog connection must be a name, not credential overrides",
            project: "name = 'orders'\nadapter = 'duckdb'\n",
            local: "[targets.dev]\ncatalog_connection = { user = 'catalog-reader' }\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "Expected 'catalog_connection' to be a non-empty string when provided",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a target may plan from its synced state",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev]\nplan_from = 'synced_state'\n",
            local: "[targets.dev]\nplan_from = 'live'\n",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "plan_from names only live or synced_state",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev]\nplan_from = 'cache'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "Expected 'plan_from' to be one of: live, synced_state",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a local target's plan_from names only live or synced_state",
            project: "name = 'orders'\nadapter = 'duckdb'\n",
            local: "[targets.dev]\nplan_from = 'cache'\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "Expected 'plan_from' to be one of: live, synced_state",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a target may keep its dynamic models paused between builds",
            project: "name = 'orders'\nadapter = 'snowflake'\n[targets.dev]\npause_dynamic = true\n",
            local: "[targets.dev]\npause_dynamic = false\n",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "pause_dynamic is a boolean",
            project: "name = 'orders'\nadapter = 'snowflake'\n[targets.dev]\npause_dynamic = 'yes'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "Expected 'pause_dynamic' to be a boolean when provided",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a project may switch Python table functions to pandas frames",
            project: "name = 'orders'\nadapter = 'snowflake'\n[defaults]\nfunction_dataframe = 'pandas'\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "a function frame library is polars or pandas",
            project: "name = 'orders'\nadapter = 'snowflake'\n[defaults]\nfunction_dataframe = 'arrow'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "Expected 'function_dataframe' to be one of: polars, pandas",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "an invalid dynamic section fails the project load",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\nheartbeat_grace = 'soon'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "dynamic.heartbeat_grace must be a fixed duration such as 30m or 2h",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a grace no longer than the heartbeat interval would expire every build",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\nheartbeat_grace = '1m'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "dynamic.heartbeat_grace must be longer than 1m: a build writes a heartbeat every minute, so a shorter grace expires builds that are still running",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "an unknown key suggests the nearest supported key",
            project: "name = 'orders'\nadapter = 'duckdb'\n[scopes]\nenforce_placment = true\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "scopes contains unknown key(s): enforce_placment. Allowed keys: enforce_placement",
                Some("did you mean 'enforce_placement'?"),
            ),
        },
        ProjectFailureTestCase {
            description: "the janitor requires query change tracking to delete tracked relations",
            project: "name = 'orders'\nadapter = 'duckdb'\n[settings]\nquery_change_tracking = false\n\
                      [janitor]\nenabled = true\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 5),
                "[janitor] delete_tracked_only = true requires query change tracking; \
                 sqlbuild_project.toml sets [settings] query_change_tracking = false",
                Some(
                    "to track which relations SQLBuild created, set this in sqlbuild_project.toml:\n\
                     \x20           [settings]\n            query_change_tracking = true",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a janitor usage window and keep_in_use load",
            project: "name = 'orders'\nadapter = 'duckdb'\n[janitor]\nenabled = true\n\
                      in_use_window = '36h'\nkeep_in_use = true\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "a calendar janitor usage window is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[janitor]\nin_use_window = '1mo'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "janitor.in_use_window must be a positive fixed duration such as '7d'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a janitor usage window that is not a duration is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[janitor]\nin_use_window = 7\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "janitor.in_use_window must be a positive fixed duration such as '7d'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a git base ref loads",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nbase_ref = 'origin/main'\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "an empty git base ref is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nbase_ref = ''\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "git.base_ref must be a non-empty git ref such as 'origin/main'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a misspelt git key suggests base_ref",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nbase_rf = 'origin/main'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "git contains unknown key(s): base_rf. Allowed keys: base_ref, since_include",
                Some("did you mean 'base_ref'?"),
            ),
        },
        ProjectFailureTestCase {
            description: "a since_include path above the repository root is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nsince_include = ['config', '../shared']\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "git.since_include must list paths relative to the repository root, such as 'config'; got '../shared'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "an absolute since_include path is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nsince_include = ['/etc/config']\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "git.since_include must list paths relative to the repository root, such as 'config'; got '/etc/config'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a since_include that is not a list is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nsince_include = 'config'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "git.since_include must be a list of strings",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a shutdown timeout over ten minutes is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[event_sinks.lifecycle]\nshutdown_timeout = '601s'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "event_sinks.lifecycle.shutdown_timeout must be a fixed duration from '0s' to '10m' such as '30s'",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a local file cannot set the shared SQL analysis policy",
            project: PROJECT,
            local: "[settings]\nrequire_sql_analysis = true\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "cannot set [settings] require_sql_analysis; it is a shared project policy that \
                 only sqlbuild_project.toml can set",
                Some(
                    "remove require_sql_analysis from sqlbuild_local.toml\n  = help: to change the \
                     policy for everyone, set this in sqlbuild_project.toml:\n            [settings]\n\
                     \x20           require_sql_analysis = true",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a local file cannot allow warehouse round trips",
            project: PROJECT,
            local: "[settings]\nallow_warehouse_round_trips = true\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "cannot set [settings] allow_warehouse_round_trips; it is a shared project policy \
                 that only sqlbuild_project.toml can set",
                Some(
                    "remove allow_warehouse_round_trips from sqlbuild_local.toml\n  = help: to \
                     change the policy for everyone, set this in sqlbuild_project.toml:\n            \
                     [settings]\n\x20           allow_warehouse_round_trips = true",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a local file cannot let inferred columns widen",
            project: PROJECT,
            local: "[settings]\nauto_widen = true\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "cannot set [settings] auto_widen; it is a shared project policy that only \
                 sqlbuild_project.toml can set",
                Some(
                    "remove auto_widen from sqlbuild_local.toml\n  = help: to change the policy \
                     for everyone, set this in sqlbuild_project.toml:\n            [settings]\n\
                     \x20           auto_widen = true",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a local file cannot let timestamps lose their finer digits",
            project: PROJECT,
            local: "[settings]\non_sub_millisecond = \"truncate\"\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "cannot set [settings] on_sub_millisecond; it is a shared project policy that only \
                 sqlbuild_project.toml can set",
                Some(
                    "remove on_sub_millisecond from sqlbuild_local.toml\n  = help: to change the \
                     policy for everyone, set this in sqlbuild_project.toml:\n            \
                     [settings]\n\x20           on_sub_millisecond = \"truncate\"",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a local file cannot turn warehouse comments off",
            project: PROJECT,
            local: "[settings]\nwarehouse_comments = false\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "cannot set [settings] warehouse_comments; it is a shared project policy that \
                 only sqlbuild_project.toml can set",
                Some(
                    "remove warehouse_comments from sqlbuild_local.toml\n  = help: to change the \
                     policy for everyone, set this in sqlbuild_project.toml:\n            [settings]\n\
                     \x20           warehouse_comments = false",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a local file cannot stop requiring descriptions",
            project: PROJECT,
            local: "[settings]\nrequire_descriptions = false\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "cannot set [settings] require_descriptions; it is a shared project policy that \
                 only sqlbuild_project.toml can set",
                Some(
                    "remove require_descriptions from sqlbuild_local.toml\n  = help: to change the \
                     policy for everyone, set this in sqlbuild_project.toml:\n            [settings]\n\
                     \x20           require_descriptions = false",
                ),
            ),
        },
        ProjectFailureTestCase {
            description: "a non-boolean require_descriptions is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[settings]\nrequire_descriptions = 'no'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "Expected 'require_descriptions' to be a boolean when provided",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a non-boolean warehouse_comments is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[settings]\nwarehouse_comments = 'no'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "Expected 'warehouse_comments' to be a boolean when provided",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a preserved target names one default schema for SQLBuild's own tables",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev]\nschema = 'preserve'\n\
                      loader_schema = 'raw'\ndefault_schema = 'ops'\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "a default schema cannot itself be preserved",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev]\nschema = 'preserve'\n\
                      default_schema = 'preserve'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 5),
                "targets.dev.default_schema must name one schema; it can't be \"preserve\" or \
                 read ${CTX:...}",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a local default schema cannot vary by model",
            project: PROJECT,
            local: "[targets.dev]\ndefault_schema = 'ops_${CTX:model.name}'\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 2),
                "targets.dev.default_schema must name one schema; it can't be \"preserve\" or \
                 read ${CTX:...}",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a path default normalizing to an existing key is rejected",
            project: "name = 'orders'\nadapter = 'duckdb'\n[path_defaults.staging]\n[path_defaults.' staging ']\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "path_defaults defines both ' staging ' and another key that normalize to \
                 'staging'. Use only the canonical model-relative form without a leading \
                 'sql/models/' prefix.",
                None,
            ),
        },
    ];

    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, test_case.local);

        let failure = first_refusal(&paths);

        assert_eq!(
            failure, test_case.expected_failure,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_git_section_when_reading_base_ref_then_returns_configured_ref() {
    let test_cases = [
        GitBaseRefTestCase {
            description: "a configured base ref",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nbase_ref = 'origin/main'\n",
            expected_base_ref: Some("origin/main"),
            expected_since_include: &[],
        },
        GitBaseRefTestCase {
            description: "included paths lose a trailing slash and keep their nesting",
            project: "name = 'orders'\nadapter = 'duckdb'\n[git]\nsince_include = ['config/', 'shared/env.toml']\n",
            expected_base_ref: None,
            expected_since_include: &["config", "shared/env.toml"],
        },
        GitBaseRefTestCase {
            description: "no git section",
            project: PROJECT,
            expected_base_ref: None,
            expected_since_include: &[],
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let config = load_git_config(&paths).expect(test_case.description);

        assert_eq!(
            (config.base_ref.as_deref(), config.since_include.as_slice()),
            (
                test_case.expected_base_ref,
                test_case
                    .expected_since_include
                    .iter()
                    .map(|path| (*path).to_owned())
                    .collect::<Vec<String>>()
                    .as_slice()
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_review_section_when_reading_then_returns_its_values_or_defaults() {
    let test_cases = [
        ReviewConfigTestCase {
            description: "every review key",
            project: "name = 'orders'\nadapter = 'duckdb'\n[review]\nagainst = 'prod'\n\
                      downstream = 'all'\nschema_prefix = 'CI_REVIEW'\ncritical_tags = ['finance']\n",
            expected_config: ReviewConfig {
                against: Some("prod".to_owned()),
                downstream: Some("all".to_owned()),
                schema_prefix: Some("CI_REVIEW".to_owned()),
                critical_tags: Some(vec!["finance".to_owned()]),
            },
        },
        ReviewConfigTestCase {
            description: "no review section",
            project: PROJECT,
            expected_config: ReviewConfig::default(),
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let config: ReviewConfig = load_review_config(&paths).expect(test_case.description);

        assert_eq!(
            config, test_case.expected_config,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_review_section_when_reading_then_it_is_rejected() {
    let test_cases = [
        ReviewConfigErrorTestCase {
            description: "an unknown downstream policy",
            project: "name = 'orders'\nadapter = 'duckdb'\n[review]\ndownstream = 'some'\n",
            expected_fragment: "review.downstream must be one of: critical, all, none",
        },
        ReviewConfigErrorTestCase {
            description: "a schema prefix that is not an identifier",
            project: "name = 'orders'\nadapter = 'duckdb'\n[review]\nschema_prefix = 'review-ci'\n",
            expected_fragment: "review.schema_prefix must start with a letter",
        },
        ReviewConfigErrorTestCase {
            description: "a misspelt review key",
            project: "name = 'orders'\nadapter = 'duckdb'\n[review]\nagaints = 'prod'\n",
            expected_fragment: "review contains unknown key(s): againts",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failure: String = format!(
            "{:?}",
            load_review_config(&paths).expect_err(test_case.description)
        );

        assert!(
            failure.contains(test_case.expected_fragment),
            "{}: {failure}",
            test_case.description
        );
    }
}

#[test]
fn given_control_section_when_reading_then_returns_its_values_and_interval_seconds() {
    let control = |sync: &str| ControlConfig {
        server: Some("https://sqlbuild.example.com".to_owned()),
        location: Some("orders-warehouse".to_owned()),
        sync_at_least_every_seconds: sync.parse().ok(),
        sync_retry_after_seconds: None,
        plan_slots: None,
    };
    let test_cases = [
        ControlConfigTestCase {
            description: "every control key with a compound interval",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\n\
                      server = 'https://sqlbuild.example.com'\nlocation = 'orders-warehouse'\n\
                      sync_at_least_every = '1h30m'\n",
            expected_config: control("5400"),
        },
        ControlConfigTestCase {
            description: "exactly the one-minute minimum",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\n\
                      server = 'https://sqlbuild.example.com'\nlocation = 'orders-warehouse'\n\
                      sync_at_least_every = '60s'\n",
            expected_config: control("60"),
        },
        ControlConfigTestCase {
            description: "off turns safety syncs off",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\n\
                      server = 'https://sqlbuild.example.com'\nlocation = 'orders-warehouse'\n\
                      sync_at_least_every = 'off'\n",
            expected_config: control("0"),
        },
        ControlConfigTestCase {
            description: "a bare zero turns safety syncs off",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\n\
                      server = 'https://sqlbuild.example.com'\nlocation = 'orders-warehouse'\n\
                      sync_at_least_every = '0'\n",
            expected_config: control("0"),
        },
        ControlConfigTestCase {
            description: "a retry wait in minutes and seconds, without the other keys",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_retry_after = '1m5s'\n",
            expected_config: ControlConfig {
                sync_retry_after_seconds: Some(65),
                ..ControlConfig::default()
            },
        },
        ControlConfigTestCase {
            description: "exactly the one-second minimum retry wait",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_retry_after = '1s'\n",
            expected_config: ControlConfig {
                sync_retry_after_seconds: Some(1),
                ..ControlConfig::default()
            },
        },
        ControlConfigTestCase {
            description: "one plan at a time",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nplan_slots = 1\n",
            expected_config: ControlConfig {
                plan_slots: Some(1),
                ..ControlConfig::default()
            },
        },
        ControlConfigTestCase {
            description: "the most plans at once",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nplan_slots = 32\n",
            expected_config: ControlConfig {
                plan_slots: Some(32),
                ..ControlConfig::default()
            },
        },
        ControlConfigTestCase {
            description: "no control section",
            project: PROJECT,
            expected_config: ControlConfig::default(),
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let config: ControlConfig = load_control_config(&paths).expect(test_case.description);

        assert_eq!(
            config, test_case.expected_config,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_control_section_when_loading_then_project_loading_rejects_it() {
    let interval = "control.sync_at_least_every must be a duration of at least '1m'";
    let retry = "control.sync_retry_after must be a duration of at least '1s' such as '30s'";
    let slots = "control.plan_slots must be a whole number from 1 to 32";
    let test_cases = [
        ReviewConfigErrorTestCase {
            description: "an interval one second under the minimum",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_at_least_every = '59s'\n",
            expected_fragment: interval,
        },
        ReviewConfigErrorTestCase {
            description: "a negative interval",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_at_least_every = '-30m'\n",
            expected_fragment: interval,
        },
        ReviewConfigErrorTestCase {
            description: "an interval that is not a duration",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_at_least_every = 'hourly'\n",
            expected_fragment: interval,
        },
        ReviewConfigErrorTestCase {
            description: "a calendar interval",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_at_least_every = '1mo'\n",
            expected_fragment: interval,
        },
        ReviewConfigErrorTestCase {
            description: "an integer interval",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_at_least_every = 1800\n",
            expected_fragment: interval,
        },
        ReviewConfigErrorTestCase {
            description: "a zero retry wait",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_retry_after = '0s'\n",
            expected_fragment: retry,
        },
        ReviewConfigErrorTestCase {
            description: "a retry wait turned off",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_retry_after = 'off'\n",
            expected_fragment: retry,
        },
        ReviewConfigErrorTestCase {
            description: "a calendar retry wait",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_retry_after = '1mo'\n",
            expected_fragment: retry,
        },
        ReviewConfigErrorTestCase {
            description: "an integer retry wait",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nsync_retry_after = 30\n",
            expected_fragment: retry,
        },
        ReviewConfigErrorTestCase {
            description: "no plan slots",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nplan_slots = 0\n",
            expected_fragment: slots,
        },
        ReviewConfigErrorTestCase {
            description: "one plan slot over the most",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nplan_slots = 33\n",
            expected_fragment: slots,
        },
        ReviewConfigErrorTestCase {
            description: "plan slots as text",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nplan_slots = '4'\n",
            expected_fragment: slots,
        },
        ReviewConfigErrorTestCase {
            description: "a misspelt control key",
            project: "name = 'orders'\nadapter = 'duckdb'\n[control]\nlocaton = 'orders-warehouse'\n",
            expected_fragment: "control contains unknown key(s): locaton",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failures: [String; 2] = [
            format!(
                "{:?}",
                load_control_config(&paths).expect_err(test_case.description)
            ),
            format!("{:?}", first_failure(&paths).expect(test_case.description)),
        ];

        for failure in failures {
            assert!(
                failure.contains(test_case.expected_fragment),
                "{}: {failure}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_changes_section_when_reading_then_returns_counts_and_reach() {
    let test_cases = [
        ChangesConfigTestCase {
            description: "both kinds of change and every node downstream",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\n\
                      counts = ['definition', 'source_data']\nreach = 'all'\n",
            expected_config: ChangesConfig {
                counts: Some(vec!["definition".to_owned(), "source_data".to_owned()]),
                reach: Some("all".to_owned()),
            },
        },
        ChangesConfigTestCase {
            description: "only new source data, reach left to the default",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\ncounts = ['source_data']\n",
            expected_config: ChangesConfig {
                counts: Some(vec!["source_data".to_owned()]),
                reach: None,
            },
        },
        ChangesConfigTestCase {
            description: "no changes section",
            project: PROJECT,
            expected_config: ChangesConfig::default(),
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let config: ChangesConfig = load_changes_config(&paths).expect(test_case.description);

        assert_eq!(
            config, test_case.expected_config,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_changes_section_when_loading_then_project_loading_rejects_it() {
    let counts = "changes.counts must list one or more of: definition, source_data";
    let test_cases = [
        ReviewConfigErrorTestCase {
            description: "an empty counts list",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\ncounts = []\n",
            expected_fragment: counts,
        },
        ReviewConfigErrorTestCase {
            description: "an unknown kind of change",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\ncounts = ['schedule']\n",
            expected_fragment: counts,
        },
        ReviewConfigErrorTestCase {
            description: "counts as one string",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\ncounts = 'definition'\n",
            expected_fragment: "changes.counts must be a list of strings",
        },
        ReviewConfigErrorTestCase {
            description: "an unknown reach",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\nreach = 'group'\n",
            expected_fragment: "changes.reach must be one of: job, all",
        },
        ReviewConfigErrorTestCase {
            description: "a misspelt changes key",
            project: "name = 'orders'\nadapter = 'duckdb'\n[changes]\ncount = ['definition']\n",
            expected_fragment: "changes contains unknown key(s): count",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failures: [String; 2] = [
            format!(
                "{:?}",
                load_changes_config(&paths).expect_err(test_case.description)
            ),
            format!("{:?}", first_failure(&paths).expect(test_case.description)),
        ];

        for failure in failures {
            assert!(
                failure.contains(test_case.expected_fragment),
                "{}: {failure}",
                test_case.description
            );
        }
    }
}

#[test]
fn given_valid_semantic_section_when_loading_then_project_loading_accepts_it() {
    let test_cases = [
        ProjectAcceptedTestCase {
            description: "a daily spine, with spaces around the model name",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic]\n\
                      time_spine = { model = ' dim_dates ', column = 'date_day', granularity = 'day' }\n",
            expected_failure: None,
        },
        ProjectAcceptedTestCase {
            description: "a semantic section without a spine",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic]\n",
            expected_failure: None,
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failure: Option<String> = first_failure(&paths).map(|failure| format!("{failure:?}"));

        assert_eq!(
            failure.as_deref(),
            test_case.expected_failure,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_semantic_section_when_loading_then_project_loading_rejects_it() {
    let test_cases = [
        ReviewConfigErrorTestCase {
            description: "a granularity semantic layers do not know",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic.time_spine]\n\
                      model = 'dim_dates'\ncolumn = 'date_day'\ngranularity = 'fortnight'\n",
            expected_fragment: "semantic.time_spine.granularity must be one of: second, minute, \
                                hour, day, week, month, quarter, year",
        },
        ReviewConfigErrorTestCase {
            description: "a spine without its column",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic.time_spine]\n\
                      model = 'dim_dates'\ngranularity = 'day'\n",
            expected_fragment: "semantic.time_spine.column must be a non-empty string",
        },
        ReviewConfigErrorTestCase {
            description: "a blank model name",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic.time_spine]\n\
                      model = ' '\ncolumn = 'date_day'\ngranularity = 'day'\n",
            expected_fragment: "semantic.time_spine.model must be a non-empty string",
        },
        ReviewConfigErrorTestCase {
            description: "the standalone tool's relation key",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic.time_spine]\n\
                      relation = 'main.dates'\ncolumn = 'date_day'\ngranularity = 'day'\n",
            expected_fragment: "semantic.time_spine contains unknown key(s): relation",
        },
        ReviewConfigErrorTestCase {
            description: "an unknown semantic setting",
            project: "name = 'orders'\nadapter = 'duckdb'\n[semantic]\nspine = 'dim_dates'\n",
            expected_fragment: "semantic contains unknown key(s): spine",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failure: String = format!("{:?}", first_failure(&paths).expect(test_case.description));

        assert!(
            failure.contains(test_case.expected_fragment),
            "{}: {failure}",
            test_case.description
        );
    }
}

#[test]
fn given_job_concurrency_limits_when_reading_for_a_target_then_its_overrides_replace_the_project_limits()
 {
    let project = "name = 'orders'\nadapter = 'duckdb'\n[job_concurrency_limits]\nsupplier_api = 1\n\
                   warehouse = 4\n[targets.prod.job_concurrency_limits]\nwarehouse = 2\n[targets.dev]\n\
                   schema = 'dev'\n";
    let test_cases = [
        JobConcurrencyLimitsTestCase {
            description: "the declared job concurrency limits, for no target",
            project,
            target: None,
            expected_job_concurrency_limits: &[("supplier_api", 1), ("warehouse", 4)],
        },
        JobConcurrencyLimitsTestCase {
            description: "a target's override",
            project,
            target: Some("prod"),
            expected_job_concurrency_limits: &[("supplier_api", 1), ("warehouse", 2)],
        },
        JobConcurrencyLimitsTestCase {
            description: "a target without overrides",
            project,
            target: Some("dev"),
            expected_job_concurrency_limits: &[("supplier_api", 1), ("warehouse", 4)],
        },
        JobConcurrencyLimitsTestCase {
            description: "a project without job concurrency limits",
            project: PROJECT,
            target: Some("dev"),
            expected_job_concurrency_limits: &[],
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let limits = load_job_concurrency_limits(&paths).expect(test_case.description);
        let job_concurrency_limits = test_case
            .target
            .map_or(&limits.declared, |target| limits.on(target));

        assert_eq!(
            job_concurrency_limits
                .iter()
                .map(|(name, limit)| (name.as_str(), *limit))
                .collect::<Vec<_>>(),
            test_case.expected_job_concurrency_limits,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_job_concurrency_limits_when_loading_then_project_loading_rejects_them() {
    let test_cases = [
        JobConcurrencyLimitsErrorTestCase {
            description: "a limit of zero",
            project: "name = 'orders'\nadapter = 'duckdb'\n[job_concurrency_limits]\nnightly = 0\n",
            local: "",
            expected_fragment: "job_concurrency_limits.nightly must be the job concurrency limit, a whole number of slots from 1 to 10000",
        },
        JobConcurrencyLimitsErrorTestCase {
            description: "a limit that is not a whole number",
            project: "name = 'orders'\nadapter = 'duckdb'\n[job_concurrency_limits]\nnightly = 'one'\n",
            local: "",
            expected_fragment: "job_concurrency_limits.nightly must be the job concurrency limit",
        },
        JobConcurrencyLimitsErrorTestCase {
            description: "a target overriding a group the project does not declare",
            project: "name = 'orders'\nadapter = 'duckdb'\n[job_concurrency_limits]\nnightly = 1\n\
                      [targets.prod.job_concurrency_limits]\nnightly_windw = 1\n",
            local: "",
            expected_fragment: "targets.prod.job_concurrency_limits.nightly_windw changes a job concurrency limit [job_concurrency_limits] does not declare",
        },
        JobConcurrencyLimitsErrorTestCase {
            description: "a local file setting a project rule",
            project: "name = 'orders'\nadapter = 'duckdb'\n[job_concurrency_limits]\nnightly = 1\n",
            local: "[targets.prod.job_concurrency_limits]\nnightly = 2\n",
            expected_fragment: "targets.prod.job_concurrency_limits is project policy; set it in \
                                sqlbuild_project.toml",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, test_case.local);

        let failure = format!("{:?}", first_failure(&paths).expect(test_case.description));

        assert!(
            failure.contains(test_case.expected_fragment),
            "{}: {failure}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_env_file_settings_when_loading_then_loading_rejects_them() {
    let test_cases = [
        EnvFileConfigErrorTestCase {
            description: "a project env_file that is not a string",
            project: "name = 'orders'\nadapter = 'duckdb'\nenv_file = 1\n",
            local: "",
            expected_fragment: "Expected 'env_file' to be a string when provided",
        },
        EnvFileConfigErrorTestCase {
            description: "a local target choosing the env file",
            project: "name = 'orders'\nadapter = 'duckdb'\n",
            local: "[targets.dev]\nenv_file = 'mine.env'\n",
            expected_fragment: "targets.dev.env_file is project configuration; set it in \
                                sqlbuild_project.toml",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, test_case.local);

        let failure = format!("{:?}", first_failure(&paths).expect(test_case.description));

        assert!(
            failure.contains(test_case.expected_fragment),
            "{}: {failure}",
            test_case.description
        );
    }
}

#[test]
fn given_dynamic_section_when_reading_then_returns_its_values_or_defaults() {
    let test_cases = [
        DynamicConfigTestCase {
            description: "a longer grace that may be ignored",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\n\
                      heartbeat_grace = '45m'\nallow_ignore_grace = true\n",
            expected_config: DynamicConfig {
                heartbeat_grace_seconds: 2_700,
                allow_ignore_grace: true,
            },
        },
        DynamicConfigTestCase {
            description: "any grace longer than the heartbeat interval",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\n\
                      heartbeat_grace = '61s'\n",
            expected_config: DynamicConfig {
                heartbeat_grace_seconds: 61,
                allow_ignore_grace: false,
            },
        },
        DynamicConfigTestCase {
            description: "no dynamic section",
            project: PROJECT,
            expected_config: DynamicConfig {
                heartbeat_grace_seconds: 1_800,
                allow_ignore_grace: false,
            },
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let config: DynamicConfig = load_dynamic_config(&paths).expect(test_case.description);

        assert_eq!(
            config, test_case.expected_config,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_dynamic_section_when_reading_then_it_is_rejected() {
    let test_cases = [
        DynamicConfigErrorTestCase {
            description: "a grace that is not a duration",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\n\
                      heartbeat_grace = 'soon'\n",
            expected_fragment: "dynamic.heartbeat_grace must be a fixed duration such as 30m or 2h",
        },
        DynamicConfigErrorTestCase {
            description: "a grace in months",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\n\
                      heartbeat_grace = '1mo'\n",
            expected_fragment: "dynamic.heartbeat_grace must be a fixed duration such as 30m or 2h",
        },
        DynamicConfigErrorTestCase {
            description: "allow_ignore_grace written as text",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\n\
                      allow_ignore_grace = 'yes'\n",
            expected_fragment: "dynamic.allow_ignore_grace must be true or false",
        },
        DynamicConfigErrorTestCase {
            description: "a misspelt dynamic key",
            project: "name = 'orders'\nadapter = 'snowflake'\n[dynamic]\n\
                      heartbeat_grase = '30m'\n",
            expected_fragment: "dynamic contains unknown key(s): heartbeat_grase",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failure: String = format!(
            "{:?}",
            load_dynamic_config(&paths).expect_err(test_case.description)
        );

        assert!(
            failure.contains(test_case.expected_fragment),
            "{}: {failure}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_testing_section_when_loading_then_it_is_rejected() {
    let test_cases = [
        ReviewConfigErrorTestCase {
            description: "an allowance that is not true or false",
            project: "name = 'orders'\nadapter = 'snowflake'\n[testing.local]\nallow = { hash = 'yes' }\n",
            expected_fragment: "[testing.local] allow takes `hash = true` or `false` for a SQLBabel known difference",
        },
        ReviewConfigErrorTestCase {
            description: "a misspelt testing.local key",
            project: "name = 'orders'\nadapter = 'snowflake'\n[testing.local]\nalow = { hash = true }\n",
            expected_fragment: "testing.local contains unknown key(s): alow",
        },
        ReviewConfigErrorTestCase {
            description: "a testing table other than local",
            project: "name = 'orders'\nadapter = 'snowflake'\n[testing.warehouse]\nallow = { hash = true }\n",
            expected_fragment: "testing contains unknown key(s): warehouse",
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, "");

        let failure: String = format!("{:?}", first_failure(&paths).expect(test_case.description));

        assert!(
            failure.contains(test_case.expected_fragment),
            "{}: {failure}",
            test_case.description
        );
    }
}

#[test]
fn given_target_sinks_when_loading_then_only_valid_sink_tables_load() {
    let test_cases = [
        ProjectFailureTestCase {
            description: "a sink with SQLLoad target keys and one switched off load",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.prod.sinks.serving]\n\
                      connection = 'clickhouse_prod'\nloader_schema = 'default'\n\
                      [targets.ci.sinks.serving]\nenabled = false\n",
            local: "",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "the local file switches off a sink the project file configures",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.dev.sinks.serving]\n\
                      connection = 'clickhouse_dev'\n",
            local: "[targets.dev.sinks.serving]\nenabled = false\n",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "the local file configures a sink the project file switches off",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.ci.sinks.serving]\n\
                      enabled = false\n",
            local: "[targets.ci.sinks.serving]\nconnection = 'clickhouse_ci'\n\
                    loader_schema = 'default'\n",
            expected_failure: None,
        },
        ProjectFailureTestCase {
            description: "enabled = false with another key is refused",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.ci.sinks.serving]\n\
                      enabled = false\nconnection = 'clickhouse_ci'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 3),
                "targets.ci.sinks.serving sets enabled = false and connection; a sink switched \
                 off on a target takes no other key, so drop connection or enabled = false",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "enabled = false with another key is refused in the local file",
            project: PROJECT,
            local: "[targets.dev.sinks.serving]\nloader_schema = 'default'\nenabled = false\n",
            expected_failure: failure_at(
                (ConfigFile::Local, 1),
                "targets.dev.sinks.serving sets enabled = false and loader_schema; a sink \
                 switched off on a target takes no other key, so drop loader_schema or \
                 enabled = false",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "enabled that is not a boolean is refused",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.ci.sinks.serving]\n\
                      enabled = 'no'\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "targets.ci.sinks.serving.enabled must be true or false",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a sink that is not a table is refused",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.ci.sinks]\nserving = 1\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 4),
                "targets.ci.sinks.serving must be a mapping",
                None,
            ),
        },
        ProjectFailureTestCase {
            description: "a sink name with a dot is refused",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.ci.sinks.\"a.b\"]\n\
                      enabled = false\n",
            local: "",
            expected_failure: failure_at(
                (ConfigFile::Project, 3),
                "targets.ci.sinks names \"a.b\"; a sink name is a letter or underscore \
                 followed by letters, digits or underscores",
                None,
            ),
        },
    ];

    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, test_case.local);

        let failure = first_refusal(&paths);

        assert_eq!(
            failure, test_case.expected_failure,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_target_control_when_loading_then_only_a_project_http_consent_loads() {
    const PROJECT: &str =
        "name = 'orders'\nadapter = 'duckdb'\n[targets.prod]\nschema = 'analytics'\n";
    let test_cases = [
        TargetControlTestCase {
            description: "a target that consents",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.prod.control]\nallow_http_login = true\n",
            local: "",
            expected_fragment: None,
        },
        TargetControlTestCase {
            description: "a consent that is not a boolean",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.prod.control]\nallow_http_login = 'yes'\n",
            local: "",
            expected_fragment: Some("targets.prod.control.allow_http_login must be true or false"),
        },
        TargetControlTestCase {
            description: "a server, which [control] sets",
            project: "name = 'orders'\nadapter = 'duckdb'\n[targets.prod.control]\n\
                      server = 'http://control.internal'\n",
            local: "",
            expected_fragment: Some("targets.prod.control contains unknown key(s): server"),
        },
        TargetControlTestCase {
            description: "a local file consenting",
            project: PROJECT,
            local: "[targets.prod.control]\nallow_http_login = true\n",
            expected_fragment: Some(
                "targets.prod.control is project configuration; set it in sqlbuild_project.toml",
            ),
        },
    ];
    for test_case in test_cases {
        let (_directory, paths) = project_directory(test_case.project, test_case.local);

        let failure: Option<String> = first_failure(&paths).map(|failure| format!("{failure:?}"));

        let matched: Option<bool> = failure.as_deref().map(|failure| {
            test_case
                .expected_fragment
                .is_some_and(|fragment| failure.contains(fragment))
        });
        assert_eq!(
            matched,
            test_case.expected_fragment.map(|_| true),
            "{}: {failure:?}",
            test_case.description
        );
    }
}

#[test]
fn given_a_rejected_setting_of_a_split_project_when_loading_then_the_message_names_where_it_is_written()
 {
    let test_cases = [
        FolderFailureTestCase {
            description: "a target key written in a folder file",
            project: "name = 'orders'\nadapter = 'duckdb'\nconfig_dir = 'config'\n",
            folder_files: &[(
                "config/targets/dev.toml",
                "\n\n[targets.dev]\nconcurrency = 0\n",
            )],
            expected_message: "config/targets/dev.toml:4 targets.dev.concurrency must be an integer >= 1",
        },
        FolderFailureTestCase {
            description: "a path default written in a folder file",
            project: "name = 'orders'\nadapter = 'duckdb'\nconfig_dir = 'config'\n",
            folder_files: &[(
                "config/defaults.toml",
                "[path_defaults.marts]\ntags = 'daily'\n",
            )],
            expected_message: "config/defaults.toml:2 path_defaults['marts'].tags must be a list",
        },
        FolderFailureTestCase {
            description: "a defaults list written in a folder file",
            project: "name = 'orders'\nadapter = 'duckdb'\nconfig_dir = 'config'\n",
            folder_files: &[("config/defaults.toml", "[defaults]\ntags = 'nightly'\n")],
            expected_message: "config/defaults.toml:2 defaults.tags must be a list of strings",
        },
        FolderFailureTestCase {
            description: "a connection name written in a folder file",
            project: "name = 'orders'\nadapter = 'duckdb'\nconfig_dir = 'config'\n",
            folder_files: &[("config/connections.toml", "[connections]\nwarehouse = 1\n")],
            expected_message: "config/connections.toml:2 connections.warehouse must be a mapping",
        },
        FolderFailureTestCase {
            description: "a top-level key of the project file keeps the project file",
            project: "name = 'orders'\nadapter = 'duckdb'\nconfig_dir = 'config'\nbogus = 1\n",
            folder_files: &[("config/targets.toml", "[targets.dev]\n")],
            expected_message: "sqlbuild_project.toml:4 the top level contains unknown key(s): bogus",
        },
    ];

    for test_case in test_cases {
        let (_directory, paths) = folder_project(test_case.project, test_case.folder_files);

        let failure = first_failure(&paths).expect(test_case.description);

        let message = failure.render(|_| "sqlbuild_project.toml".to_owned());
        assert!(
            message.starts_with(test_case.expected_message),
            "{}: {message}",
            test_case.description
        );
    }
}
