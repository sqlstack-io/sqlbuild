//! Which commands and flags an ad-hoc run accepts; anything not listed is refused.

/// Verbs a person may plan; workers launch only those the control plane lists.
pub(crate) const ADHOC_VERBS: [&str; 8] = [
    "build",
    "test",
    "seed",
    "audit",
    "freshness",
    "load",
    "clone",
    "janitor",
];

/// The verb that copies its selection from another target into the run's target.
pub(crate) const CLONE_VERB: &str = "clone";

/// Node kinds a clone copies; it leaves every other selected kind alone.
pub(crate) const CLONE_KINDS: [&str; 5] = ["model", "seed", "source", "udf", "table_fn"];

/// The flag naming the target a clone copies from, which `sqb clone` requires.
pub(crate) const CLONE_ORIGIN_FLAG: &str = "--from";
/// The parser destination of `--from`.
pub(crate) const CLONE_ORIGIN_DEST: &str = "from_target";

/// The verb that cleans up the whole target; it selects nothing.
pub(crate) const JANITOR_VERB: &str = "janitor";

/// The destination a janitor run always sets: nobody is there to confirm its plan.
pub(crate) const AUTO_APPROVE_DEST: &str = "auto_approve";

/// The verb that runs only the loaders of managed sources, planned as a build of those sources.
pub(crate) const LOAD_VERB: &str = "load";

/// The build settings a load runs with: loaders on, no tests or audits, as `sqb load` does.
pub(crate) const LOAD_BUILD_SETTINGS: [(&str, bool); 3] = [
    (LOAD_SOURCES_DEST, true),
    ("run_tests", false),
    ("run_audits", false),
];

/// The destination `--load` and `--no-load` share.
pub(crate) const LOAD_SOURCES_DEST: &str = "load_sources";

/// The destination `--reload` sets; it implies loading.
pub(crate) const RELOAD_DEST: &str = "reload";

/// The destination `--vars` sets; its JSON object becomes the run's `vars` setting.
pub(crate) const VARS_DEST: &str = "vars";

/// The converter that reads `--vars` as a JSON object.
pub(crate) const VARS_CONVERTER: &str = "parse_cli_vars";

/// The verb whose settings must also form valid job settings.
pub(crate) const BUILD_VERB: &str = "build";

/// Verbs that select SQL unit tests by `test:` or by name, as on the command line.
pub(crate) const UNIT_TEST_VERBS: [&str; 2] = ["build", "test"];

/// The published kind of a SQL unit test.
pub(crate) const SQL_TEST_KIND: &str = "sql_test";

/// The verb that runs only the seeds of its selection.
pub(crate) const SEED_VERB: &str = "seed";

/// The verb that observes sources, including those upstream of selected models.
pub(crate) const FRESHNESS_VERB: &str = "freshness";

/// The parser destination holding the verb itself, which is not a setting.
pub(crate) const COMMAND_DEST: &str = "command";
/// `--no-inherit` clears it: the command takes a past run's nodes, not its settings. It is not a run setting.
pub(crate) const INHERIT_DEST: &str = "inherit";
/// The flag that clears [`INHERIT_DEST`], found by a raw scan when the ad-hoc grammar can't read a command.
pub(crate) const NO_INHERIT_FLAG: &str = "--no-inherit";

/// Commands whose run selectors read past runs and select audits though they take no `--no-inherit`: they check what they select rather than run it.
pub(crate) const PAST_RUN_ONLY_COMMANDS: [&str; 1] = ["check"];

/// The destination holding the kinds `--changed=` counts; the job setting carries them as `changed`.
pub(crate) const CHANGED_COUNTS_DEST: &str = "changed_counts";

/// The job setting `--changed` becomes.
pub(crate) const CHANGED_DEST: &str = "changed";

/// The destination `--no-python` clears; only a build with Python nodes resolves them.
pub(crate) const INCLUDE_PYTHON_DEST: &str = "include_python";

/// Parser destinations that carry selectors, resolved to exact node keys on the server.
pub(crate) const SELECTOR_DESTS: [&str; 3] = ["select", "exclude", "positional_select"];

/// Destinations an ad-hoc run may set; the control plane gates history rewrites and warehouses.
pub(crate) const ALLOWED_DESTS: [&str; 40] = [
    "max_microbatches",
    "changed",
    "reach",
    "run_tests",
    "build_functions",
    "run_audits",
    "ignore_audit_failures",
    "include_python",
    "fail_fast",
    "concurrency",
    "test_timeout",
    "selection_diagnostics",
    "verbose",
    "case",
    "inspect",
    "state",
    "fail_on_error",
    "fail_on_stale",
    "full_refresh",
    "start_cursor",
    "end_cursor",
    "start_cursor_ts",
    "end_cursor_ts",
    "start_cursor_int",
    "end_cursor_int",
    "allow_snapshot_full_refresh",
    "allow_snapshot_schema_change",
    "allow_table_type_downgrade",
    "allow_retention_decrease",
    "allow_type_change_rebuild",
    "warehouse",
    "load_sources",
    "reload",
    "vars",
    "from_target",
    "hard_copy",
    "retention_days",
    "direct_state_history_versions",
    "keep_in_use",
    "auto_approve",
];

/// Parser converters that take whole numbers; the table names them as Python does.
pub(crate) const INTEGER_CONVERTERS: [&str; 2] = ["int", POSITIVE_INTEGER_CONVERTER];

/// The converter that also refuses zero and negative numbers.
pub(crate) const POSITIVE_INTEGER_CONVERTER: &str = "_positive_integer";

/// Refused destinations: the flag people typed and why an ad-hoc run cannot honour it.
pub(crate) const REFUSED_DESTS: [(&str, &str, &str); 27] = [
    (
        "select_file",
        "--select-file",
        "it reads a file on the run process",
    ),
    (
        "allow_missing_migration_origin",
        "--allow-missing-migration-origin",
        "it can lose data",
    ),
    ("defer_to", "--defer-to", "it reads another target"),
    (
        "defer_sources_to",
        "--defer-sources-to",
        "it reads another target",
    ),
    (
        "defer_clone_from",
        "--defer-clone-from",
        "it clones from another target",
    ),
    (
        "no_sql_validation",
        "--no-sql-analysis",
        "run processes always verify the published SQL",
    ),
    (
        "no_cache",
        "--no-cache",
        "run processes manage their own cache",
    ),
    (
        "discover",
        "--discover",
        "run processes run the discovered sets the snapshot saved",
    ),
    (
        "target",
        "--target",
        "the run's target is the one you are viewing",
    ),
    (
        "project_dir",
        "--project-dir",
        "run processes run the published project",
    ),
    (
        "dbt_project_dir",
        "--dbt-project-dir",
        "run processes run the published project",
    ),
    (
        "dbt_profiles_dir",
        "--dbt-profiles-dir",
        "run processes run the published project",
    ),
    (
        "dbt_target",
        "--dbt-target",
        "run processes run the published project",
    ),
    (
        "dbt_target_path",
        "--dbt-target-path",
        "run processes run the published project",
    ),
    ("json", "--json", "run processes own the run's output"),
    (
        "json_output",
        "--json-output",
        "run processes own the run's output",
    ),
    (
        "event_output",
        "--event-output",
        "run processes own the run's output",
    ),
    (
        "manifest",
        "--manifest",
        "run processes own the run's output",
    ),
    (
        "no_color",
        "--no-color",
        "run processes own the run's output",
    ),
    ("debug", "--debug", "it prints executed SQL"),
    ("help", "--help", "help is not a run"),
    ("version", "--version", "it is not a run"),
    (
        "since",
        "--since",
        "it needs the run process's Git checkout",
    ),
    (
        "explain",
        "--explain",
        "it needs the run process's Git checkout",
    ),
    (
        "to_target",
        "--to",
        "the run's target is the one you are viewing",
    ),
    (
        "as_target",
        "--as",
        "the run's target is the one you are viewing",
    ),
    (
        "drop_old_name_views",
        "--drop-old-name-view",
        "it drops a live view early; run sqb janitor yourself for that",
    ),
];

/// Replacements suggested for a selector value nothing matches: at most this many, at least this similar.
pub(crate) const SUGGESTION_LIMIT: usize = 3;
pub(crate) const SUGGESTION_CUTOFF: f64 = 0.6;

/// The folder of a node at the project root, which no `path:` selector names.
pub(crate) const PROJECT_FOLDER: &str = ".";

/// `kind:function` selects both function kinds; the vocabulary lists it with their combined count.
pub(crate) const FUNCTION_KIND_ALIAS: &str = "function";
pub(crate) const FUNCTION_KINDS: [&str; 2] = ["udf", "table_fn"];

/// The selector type of a bare name, and of a bare name with glob characters, as a refusal reports them.
pub(crate) const NAME_SELECTOR: &str = "name";
pub(crate) const GLOB_SELECTOR: &str = "glob";
pub(crate) const GLOB_CHARACTERS: [char; 3] = ['*', '?', '['];

/// The selector type naming jobs and job groups.
pub(crate) const JOB_SELECTOR: &str = "job";

/// What joins the parts of one selector token into their intersection, as in `job:<group>,orders`.
pub(crate) const SELECTOR_INTERSECTION: char = ',';

/// The long flag a build selects nodes with, as a member's build selects each audit it reruns.
pub(crate) const SELECT_FLAG: &str = "--select";

/// The short option of `--select`, which takes its value attached as in `-sorders`.
pub(crate) const SHORT_SELECT_FLAG: &str = "-s";

/// The key prefix of a published load, whose deps may name Python nodes.
pub(crate) const LOAD_KEY_PREFIX: &str = "load:";

/// What follows the program name in the command parser's own refusals, as in `sqb build: error[C900]: unrecognized arguments: --everything`.
pub(crate) const PARSER_ERROR: &str = ": error[";
/// What ends the code of a parser refusal, before its message.
pub(crate) const PARSER_ERROR_END: &str = "]: ";
/// How the command parser starts a refusal of words it does not know.
pub(crate) const UNRECOGNIZED_ARGUMENTS: &str = "unrecognized arguments: ";
/// How the command parser starts a refusal of one option's value, as in `argument --vars: expected one argument`.
pub(crate) const ARGUMENT_ERROR: &str = "argument ";
/// What separates a named job from its member's refusal, as in `limited_job: S007: unknown selector name 'zzz'`.
pub(crate) const MEMBER_REFUSAL_SEPARATOR: &str = ": ";
