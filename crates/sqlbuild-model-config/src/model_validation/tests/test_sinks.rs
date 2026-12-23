use crate::model_sinks::main::model_sink_entries::model_sink_entries;
use crate::model_sinks::models::ModelSinkEntry;
use crate::model_validation::tests::helpers::{sink_outcome, sinks, strings, table_with, to};
use crate::model_validation::tests::test_types::{SinkEntriesTestCase, SinkValidateTestCase};
use crate::tests::test_types::Value;

const PROJECT: &str = "sqlbuild_project.toml";
const LOCAL: &str = "sqlbuild_local.toml";

#[test]
fn given_model_sinks_when_validating_then_each_target_covers_them() {
    let test_cases = [
        SinkValidateTestCase {
            description: "a model without sinks passes in a project with no sinks",
            config: vec![("materialized", Value::Str("table"))],
            targets: &[("prod", PROJECT, &[]), ("dev", LOCAL, &[])],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "a sink every target configures passes",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("table", Value::Str("orders_summary")),
            ]])),
            targets: &[
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
                ("ci", PROJECT, &[("serving", true, PROJECT)]),
            ],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "a target that switches the sink off passes",
            config: table_with(sinks(vec![vec![to("serving")]])),
            targets: &[
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
                ("ci", PROJECT, &[("serving", false, PROJECT)]),
            ],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "a sink the project file configures and the local file switches off passes",
            config: table_with(sinks(vec![vec![to("serving")]])),
            targets: &[("dev", PROJECT, &[("serving", false, LOCAL)])],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "a target missing the sink is refused",
            config: table_with(sinks(vec![vec![to("serving")]])),
            targets: &[
                ("ci", PROJECT, &[]),
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
            ],
            expected_outcome: "model 'orders_daily' uses sink 'serving', which target ci doesn't \
                               configure; add [targets.ci.sinks.serving] to sqlbuild_project.toml, \
                               or set enabled = false there",
        },
        SinkValidateTestCase {
            description: "a target only the local file defines is refused when it lacks the sink",
            config: table_with(sinks(vec![vec![to("serving")]])),
            targets: &[
                ("mine", LOCAL, &[]),
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
            ],
            expected_outcome: "model 'orders_daily' uses sink 'serving', which target mine doesn't \
                               configure; add [targets.mine.sinks.serving] to sqlbuild_local.toml, \
                               or set enabled = false there",
        },
        SinkValidateTestCase {
            description: "a sink no target configures in a project without targets is refused",
            config: table_with(sinks(vec![vec![to("serving")]])),
            targets: &[],
            expected_outcome: "model 'orders_daily' uses sink 'serving', which no target \
                               configures; add [targets.<target>.sinks.serving] to \
                               sqlbuild_project.toml",
        },
        SinkValidateTestCase {
            description: "two sinks pass when every target covers both",
            config: table_with(sinks(vec![
                vec![to("serving"), ("write_strategy", Value::Str("replace"))],
                vec![to("archive"), ("table", Value::Str("orders_archive"))],
            ])),
            targets: &[(
                "prod",
                PROJECT,
                &[("serving", true, PROJECT), ("archive", false, PROJECT)],
            )],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "the second of two sinks is checked too",
            config: table_with(sinks(vec![vec![to("serving")], vec![to("archive")]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily' uses sink 'archive', which target prod doesn't \
                               configure; add [targets.prod.sinks.archive] to \
                               sqlbuild_project.toml, or set enabled = false there",
        },
        SinkValidateTestCase {
            description: "a sink listed twice is refused",
            config: table_with(sinks(vec![vec![to("serving")], vec![to("serving")]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sinks lists sink 'serving' twice",
        },
        SinkValidateTestCase {
            description: "an entry without `to` is refused",
            config: table_with(sinks(vec![vec![("table", Value::Str("orders_summary"))]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': each sinks entry names its sink with `to <sink>`",
        },
        SinkValidateTestCase {
            description: "sinks that is not a list of entries is refused",
            config: table_with(Value::Str("serving")),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sinks must be a list of sink entries such as \
                               sinks ((to serving, table orders_summary, write_strategy replace))",
        },
        SinkValidateTestCase {
            description: "a sink on a view passes",
            config: vec![
                ("materialized", Value::Str("view")),
                ("sinks", sinks(vec![vec![to("serving")]])),
            ],
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "a sink on a dynamic model without refresh_on_build is refused",
            config: vec![
                ("materialized", Value::Str("dynamic")),
                ("sinks", sinks(vec![vec![to("serving")]])),
            ],
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily' has sink 'serving' but is a dynamic model the \
                               warehouse refreshes itself; set refresh_on_build true or remove the \
                               sink",
        },
        SinkValidateTestCase {
            description: "a sink on a dynamic model with refresh_on_build false is refused",
            config: vec![
                ("materialized", Value::Str("dynamic")),
                ("refresh_on_build", Value::Bool(false)),
                ("sinks", sinks(vec![vec![to("serving")]])),
            ],
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily' has sink 'serving' but is a dynamic model the \
                               warehouse refreshes itself; set refresh_on_build true or remove the \
                               sink",
        },
        SinkValidateTestCase {
            description: "a sink on a dynamic model a build refreshes passes",
            config: vec![
                ("materialized", Value::Str("dynamic")),
                ("refresh_on_build", Value::Bool(true)),
                ("sinks", sinks(vec![vec![to("serving")]])),
            ],
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "with a targets list, unlisted targets that say nothing pass",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("targets", strings(&["prod"])),
            ]])),
            targets: &[
                ("ci", PROJECT, &[]),
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
            ],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "with a targets list, a listed target that says nothing is refused",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("targets", strings(&["prod", "ci"])),
            ]])),
            targets: &[
                ("ci", PROJECT, &[]),
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
            ],
            expected_outcome: "model 'orders_daily' uses sink 'serving', which target ci doesn't \
                               configure; add [targets.ci.sinks.serving] to sqlbuild_project.toml, \
                               or drop ci from the sink's targets",
        },
        SinkValidateTestCase {
            description: "a targets list naming a target that switches the sink off is refused",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("targets", strings(&["dev"])),
            ]])),
            targets: &[("dev", PROJECT, &[("serving", false, LOCAL)])],
            expected_outcome: "model 'orders_daily' lists target dev for sink 'serving', but sink \
                               'serving' is disabled on dev (enabled = false in \
                               sqlbuild_local.toml); drop dev from the sink's targets, or \
                               configure it there",
        },
        SinkValidateTestCase {
            description: "a targets list naming an unknown target is refused",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("targets", strings(&["qa"])),
            ]])),
            targets: &[
                ("ci", PROJECT, &[("serving", true, PROJECT)]),
                ("prod", PROJECT, &[("serving", true, PROJECT)]),
            ],
            expected_outcome: "model 'orders_daily': sink 'serving': targets names unknown target \
                               'qa'; the project's targets are ci, prod",
        },
        SinkValidateTestCase {
            description: "full_refresh false passes",
            config: table_with(sinks(vec![vec![
                to("crm"),
                ("write_strategy", Value::Str("merge")),
                ("full_refresh", Value::Bool(false)),
            ]])),
            targets: &[("prod", PROJECT, &[("crm", true, PROJECT)])],
            expected_outcome: "accepted",
        },
        SinkValidateTestCase {
            description: "a full_refresh that is not a boolean is refused",
            config: table_with(sinks(vec![vec![
                to("crm"),
                ("full_refresh", Value::Str("no")),
            ]])),
            targets: &[("prod", PROJECT, &[("crm", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sink 'crm': full_refresh must be true or false",
        },
        SinkValidateTestCase {
            description: "a table that is not text is refused rather than read as the model's name",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("table", Value::Int(2024)),
            ]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sink 'serving': table must be a table name",
        },
        SinkValidateTestCase {
            description: "an empty table is refused rather than read as the model's name",
            config: table_with(sinks(vec![vec![to("serving"), ("table", Value::Str(" "))]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sink 'serving': table must be a table name",
        },
        SinkValidateTestCase {
            description: "an entry setting name is refused and pointed to table",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("name", Value::Str("orders")),
            ]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sink 'serving': a sinks entry can't set name; \
                               a sink delivers the model's rows, so name the table it writes with \
                               `table <table>`",
        },
        SinkValidateTestCase {
            description: "an entry setting sql is refused and pointed to table",
            config: table_with(sinks(vec![vec![
                to("serving"),
                ("sql", Value::Str("SELECT 1")),
            ]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sink 'serving': a sinks entry can't set sql; \
                               a sink delivers the model's rows, so name the table it writes with \
                               `table <table>`",
        },
        SinkValidateTestCase {
            description: "an empty targets list is refused as empty",
            config: table_with(sinks(vec![vec![to("serving"), ("targets", strings(&[]))]])),
            targets: &[("prod", PROJECT, &[("serving", true, PROJECT)])],
            expected_outcome: "model 'orders_daily': sink 'serving': targets must not be empty",
        },
    ];

    for test_case in test_cases {
        let outcome = sink_outcome(test_case.config, test_case.targets);

        assert_eq!(
            outcome, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_sink_entries_when_reading_them_then_full_refresh_defaults_to_true() {
    let test_cases = [
        SinkEntriesTestCase {
            description: "an entry without full_refresh is reloaded by its model's full refresh",
            sinks: sinks(vec![vec![to("serving")]]),
            expected_entries: vec![ModelSinkEntry {
                sink: "serving".to_owned(),
                targets: None,
                full_refresh: true,
                windowed: false,
            }],
        },
        SinkEntriesTestCase {
            description: "full_refresh false and a targets list are read",
            sinks: sinks(vec![vec![
                to("crm"),
                ("targets", strings(&["prod"])),
                ("full_refresh", Value::Bool(false)),
            ]]),
            expected_entries: vec![ModelSinkEntry {
                sink: "crm".to_owned(),
                targets: Some(vec!["prod".to_owned()]),
                full_refresh: false,
                windowed: false,
            }],
        },
        SinkEntriesTestCase {
            description: "a cursor delete_insert entry takes a cursor window",
            sinks: sinks(vec![vec![
                to("crm"),
                ("cursor_column", Value::Str("order_date")),
                ("write_strategy", Value::Str("delete_insert")),
            ]]),
            expected_entries: vec![ModelSinkEntry {
                sink: "crm".to_owned(),
                targets: None,
                full_refresh: true,
                windowed: true,
            }],
        },
        SinkEntriesTestCase {
            description: "a cursor merge entry takes no cursor window",
            sinks: sinks(vec![vec![
                to("crm"),
                ("cursor_column", Value::Str("order_date")),
                ("write_strategy", Value::Str("merge")),
            ]]),
            expected_entries: vec![ModelSinkEntry {
                sink: "crm".to_owned(),
                targets: None,
                full_refresh: true,
                windowed: false,
            }],
        },
    ];

    for test_case in test_cases {
        let entries = model_sink_entries("orders_daily", &test_case.sinks);

        assert_eq!(
            entries,
            Ok(test_case.expected_entries),
            "{}",
            test_case.description
        );
    }
}
