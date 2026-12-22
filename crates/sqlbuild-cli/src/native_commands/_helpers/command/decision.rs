//! Resolve native invocations and control-service settings from parsed arguments.

use crate::native_commands::constants::{
    CONTROL_URL_FILE_SUFFIX, DEFAULT_CONTROL_DATABASE_VARIABLE,
};
use crate::snapshot_files::constants::DEFAULT_SNAPSHOT_FILES_DAYS;
use dagnet_cli::server_config::main::bytes_setting::bytes_setting;
use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::main::text::text;
use dagnet_commands::argv::main::texts::texts;
use dagnet_server::run_output::models::OutputStore;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::run_output::main::open_output_store::open_output_store;
use sqlbuild_orchestration::run_output::models::OutputSettings;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use dagnet_auth::credentials::models::AuditRetention;
use dagnet_server::acknowledgements::models::AttentionSnooze;
use dagnet_server::api::models::{AnonymousRepublish, AnonymousRunReads};
use dagnet_store::store::errors::ControlError;
use serde_json::json;

use dagnet_server::api::models::{ApiAuthentication, HumanLogin};
use sqlbuild_orchestration::api::models::ServerFacts;
use sqlbuild_orchestration::lost_runs::models::StaleClaimTimeout;
use sqlbuild_orchestration::runs::models::RunLogRetention;
use sqlbuild_orchestration::snapshots::models::SnapshotRetention;
use sqlbuild_orchestration::warehouse_metadata::models::{
    StateHistoryRetention, StatisticsRetention,
};

use crate::argv::constants::{JSON_OPTION, REVIEW_PROG};
use crate::dispatch::main::invocation_policy::invocation_policy;
use crate::dispatch::models::{CommandFacts, InvocationPolicy};

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::constants::{
    CLEAN_COMMAND, INIT_COMMAND, RULES_COMMAND, RULES_LIST_ACTION, RULES_SHOW_ACTION,
    SKILLS_COMMAND,
};
use crate::native_commands::errors::PythonNeeded;
use crate::native_commands::models::{
    CostOptions, NativeCommand, NativeInvocation, RulesAction, RulesOptions, SkillsOptions,
};
use crate::server_config::models::ServerConfig;
use dagnet_cli::server_config::models::{
    AnonymousRunReadsSection, RunReadPermission, ServerSection,
};
use dagnet_commands::argv::models::{ArgvOutcome, Namespace, Stream, Value};
use dagnet_server::health::models::ServerHealth;
use sqlbuild_core::cost_command::constants::DESCENDING_ORDER;
use sqlbuild_orchestration::health::models::{
    ServerRequestRetention, ServerRequestThreshold, SlowRequestLimit,
};
use sqlbuild_orchestration::snapshots::models::SnapshotCacheLimit;

/// Whether `sqb review --json` failed to parse, which Python reports as a JSON document.
pub(crate) fn review_json_failure(arguments: &[String], outcome: &ArgvOutcome) -> bool {
    arguments.iter().any(|argument| argument == JSON_OPTION)
        && outcome
            .usage_failure
            .as_ref()
            .is_some_and(|failure| failure.prog == REVIEW_PROG)
}

pub(crate) fn control_address(
    namespace: &Namespace,
    standalone: bool,
    server: &ServerSection,
) -> Result<Option<SocketAddr>, ControlError> {
    if standalone {
        return Ok(None);
    }
    let host = match text(namespace, "control_host") {
        Some(host) => host
            .parse()
            .map_err(|_| ControlError::Invalid("--host must be an IP address".into()))?,
        None => server.host.unwrap_or(IpAddr::from([127, 0, 0, 1])),
    };
    let port = match namespace.get("control_port") {
        Some(Value::Int(value)) => value
            .parse::<u16>()
            .map_err(|_| ControlError::Invalid("--port must be between 0 and 65535".into()))?,
        _ => server.port.unwrap_or(8000),
    };
    Ok(Some(SocketAddr::new(host, port)))
}

/// API settings are validated together before any store is opened; `standalone` always runs the scheduler.
pub(crate) fn control_api_settings(
    namespace: &Namespace,
    standalone: bool,
    config: &ServerConfig,
) -> Result<(ApiAuthentication, ServerFacts), ControlError> {
    let retention = &config.retention;
    let statistics = match retention_setting(
        namespace,
        "statistics-retention-days",
        ("statistics_days", retention.statistics_days),
    )? {
        Some(days) => StatisticsRetention::days(days)?,
        None => StatisticsRetention::default(),
    };
    let audit = match retention_setting(
        namespace,
        "audit-retention-days",
        ("audit_days", retention.audit_days),
    )? {
        Some(days) => AuditRetention::days(days)?,
        None => AuditRetention::default(),
    };
    let snapshots = match retention_setting(
        namespace,
        "snapshot-retention-count",
        ("snapshot_count", retention.snapshot_count),
    )? {
        Some(count) => SnapshotRetention::count(count)?,
        None => SnapshotRetention::default(),
    };
    let state_history = match retention_setting(
        namespace,
        "state-history-retention-versions",
        ("state_history_versions", retention.state_history_versions),
    )? {
        Some(versions) => StateHistoryRetention::versions(versions)?,
        None => StateHistoryRetention::default(),
    };
    let defaults = RunLogRetention::default();
    let run_logs = RunLogRetention::new(
        retention_setting(
            namespace,
            "run-log-retention-days",
            ("run_log_days", retention.run_log_days),
        )?
        .unwrap_or(defaults.days()),
        retention_setting(
            namespace,
            "run-log-retention-count",
            ("run_log_count", retention.run_log_count),
        )?
        .unwrap_or(defaults.count()),
    )?;
    let authentication = control_authentication(namespace, config)?;
    let origin = authentication.login.origin().map(str::to_owned);
    Ok((
        authentication,
        ServerFacts {
            origin,
            version: env!("CARGO_PKG_VERSION").into(),
            scheduler: scheduler_enabled(namespace, standalone, &config.server),
            anonymous_republish: AnonymousRepublish {
                allowed: config.server.allow_anonymous_republish.unwrap_or(false),
                locations: config.server.anonymous_republish_locations.clone(),
            },
            anonymous_run_reads: anonymous_run_reads(&config.server.anonymous_run_reads)?,
            health: ServerHealth::new(
                env!("CARGO_PKG_VERSION"),
                scheduler_enabled(namespace, standalone, &config.server),
            ),
            output: None,
            audit,
            statistics,
            snapshots,
            run_logs,
            state_history,
            pool_caps: Default::default(),
            slow_request: config
                .server
                .slow_request_ms
                .map_or_else(SlowRequestLimit::default, |millis| {
                    SlowRequestLimit(Duration::from_millis(u64::from(millis)))
                }),
            server_request_threshold: config
                .server
                .server_request_threshold_ms
                .map_or_else(ServerRequestThreshold::default, |millis| {
                    ServerRequestThreshold(Duration::from_millis(u64::from(millis)))
                }),
            server_requests: retention.server_request_days.map_or_else(
                || Ok(ServerRequestRetention::default()),
                ServerRequestRetention::days,
            )?,
            snapshot_cache: bytes_setting(&config.server.snapshot_cache, "[server] snapshot_cache")
                .map_err(ControlError::Invalid)?
                .map_or_else(SnapshotCacheLimit::default, SnapshotCacheLimit),
            attention_snooze: match &config.server.attention_snooze {
                Some(text) => AttentionSnooze::parse(text).map_err(|error| match error {
                    ControlError::Invalid(message) => {
                        ControlError::Invalid(format!("[server] {message}"))
                    }
                    other => other,
                })?,
                None => AttentionSnooze::default(),
            },
            stale_claim_timeout: match &config.server.stale_claim_timeout {
                Some(text) => StaleClaimTimeout::parse(text).map_err(|error| match error {
                    ControlError::Invalid(message) => {
                        ControlError::Invalid(format!("[server] {message}"))
                    }
                    other => other,
                })?,
                None => StaleClaimTimeout::default(),
            },
        },
    ))
}

/// Days a local location keeps an older snapshot's file copy, from the flag, then `[retention] snapshot_files_days`.
pub(crate) fn snapshot_files_days(
    namespace: &Namespace,
    config: &ServerConfig,
) -> Result<u16, ControlError> {
    Ok(retention_setting(
        namespace,
        "snapshot-files-retention-days",
        ("snapshot_files_days", config.retention.snapshot_files_days),
    )?
    .unwrap_or(DEFAULT_SNAPSHOT_FILES_DAYS))
}

/// `--no-scheduler` wins over `[server] scheduler`; the standalone scheduler always schedules.
pub(crate) fn scheduler_enabled(
    namespace: &Namespace,
    standalone: bool,
    server: &ServerSection,
) -> bool {
    standalone || !flag(namespace, "control_no_scheduler") && server.scheduler.unwrap_or(true)
}

/// Zero and out-of-range values name the flag, or the `[retention]` key, before any type-specific check runs.
fn retention_setting(
    namespace: &Namespace,
    flag: &str,
    (key, file): (&str, Option<u16>),
) -> Result<Option<u16>, ControlError> {
    match namespace.get(&format!("control_{}", flag.replace('-', "_"))) {
        Some(Value::Int(value)) => match value.parse::<u16>() {
            Ok(setting) if setting > 0 => Ok(Some(setting)),
            _ => Err(ControlError::Invalid(format!(
                "--{flag} must be between 1 and 65535"
            ))),
        },
        _ => match file {
            Some(0) => Err(ControlError::Invalid(format!(
                "[retention] {key} must be between 1 and 65535"
            ))),
            setting => Ok(setting),
        },
    }
}

fn control_authentication(
    namespace: &Namespace,
    config: &ServerConfig,
) -> Result<ApiAuthentication, ControlError> {
    let password = text(namespace, "control_password_origin")
        .or_else(|| config.server.password_origin.clone());
    let login = match (password, config.trusted_proxy.clone(), config.oidc.clone()) {
        (None, None, None) => HumanLogin::None,
        (Some(origin), None, None) => HumanLogin::Password(origin),
        (None, Some(settings), None) => HumanLogin::TrustedProxy(settings),
        (None, None, Some(settings)) => HumanLogin::Oidc(settings),
        (_, Some(_), _) => {
            return Err(ControlError::Invalid(
                "trusted-proxy authentication cannot be combined with other human authentication modes".into(),
            ));
        }
        _ => {
            return Err(ControlError::Invalid(
                "OIDC authentication cannot be combined with other human authentication modes"
                    .into(),
            ));
        }
    };
    Ok(ApiAuthentication {
        login,
        default_role: serde_json::from_value(json!(
            text(namespace, "control_default_role")
                .or_else(|| config.server.default_role.clone())
                .unwrap_or_else(|| "none".into())
        ))
        .map_err(|_| ControlError::Invalid("default role must be none or viewer".into()))?,
    })
}

/// The variable naming the control database: `--database-env`, then `[server] database_env`.
pub(crate) fn control_database_variable(namespace: &Namespace, server: &ServerSection) -> String {
    text(namespace, "control_database_env")
        .or_else(|| server.database_env.clone())
        .unwrap_or_else(|| DEFAULT_CONTROL_DATABASE_VARIABLE.into())
}

/// The control database URL: `variable`, or the file `variable` with `_FILE` names, which is read again when the database rejects the server's login; the project's SQLite store without either. Setting both is an error.
pub(crate) fn control_database(
    namespace: &Namespace,
    variable: &str,
) -> Result<String, ControlError> {
    let file_variable = format!("{variable}{CONTROL_URL_FILE_SUFFIX}");
    match (
        std::env::var_os(variable).is_some(),
        control_url_file(variable),
    ) {
        (true, Some(_)) => {
            return Err(ControlError::Invalid(format!(
                "both {variable} and {file_variable} are set; set only one of them"
            )));
        }
        (false, Some(path)) => return ControlStore::read_url_file(&path),
        (_, None) => {}
    }
    match std::env::var(variable) {
        Ok(value) => Ok(value),
        Err(std::env::VarError::NotPresent) => Ok(PathBuf::from(
            text(namespace, "project_dir").unwrap_or_else(|| ".".into()),
        )
        .join(".sqlbuild/control.sqlite3")
        .to_string_lossy()
        .into_owned()),
        Err(std::env::VarError::NotUnicode(_)) => Err(ControlError::Invalid(
            "control database variable must be UTF-8".into(),
        )),
    }
}

/// The file `variable` with `_FILE` names, holding the control database URL.
pub(crate) fn control_url_file(variable: &str) -> Option<PathBuf> {
    std::env::var_os(format!("{variable}{CONTROL_URL_FILE_SUFFIX}")).map(PathBuf::from)
}

fn rules_command(namespace: &Namespace) -> Result<NativeCommand, PythonNeeded> {
    let action: RulesAction = match text(namespace, "rules_command").as_deref() {
        None | Some(RULES_LIST_ACTION) => RulesAction::List,
        Some(RULES_SHOW_ACTION) => RulesAction::Show,
        Some(_) => return Err(PythonNeeded::Command),
    };
    Ok(NativeCommand::Rules(RulesOptions {
        action,
        selector: text(namespace, "rules_rule_selector"),
        json: flag(namespace, "json"),
    }))
}

fn native_command(
    command: Option<&str>,
    namespace: &Namespace,
) -> Result<NativeCommand, PythonNeeded> {
    match command {
        None | Some(CLEAN_COMMAND) => Ok(NativeCommand::Nothing),
        Some(INIT_COMMAND) => Ok(NativeCommand::Init),
        Some(SKILLS_COMMAND) => Ok(NativeCommand::Skills(SkillsOptions {
            global_install: flag(namespace, "skills_global"),
            targets: texts(namespace, "skills_target").ok_or(PythonNeeded::Arguments)?,
            force: flag(namespace, "skills_force"),
        })),
        Some(RULES_COMMAND) => rules_command(namespace),
        Some("cost") => Ok(NativeCommand::Cost(CostOptions {
            selector: text(namespace, "cost_selector").unwrap_or_else(|| "latest".to_owned()),
            limit: match namespace.get("cost_limit") {
                None | Some(Value::None) => None,
                Some(Value::Int(value)) => {
                    Some(value.parse().map_err(|_| PythonNeeded::Arguments)?)
                }
                _ => return Err(PythonNeeded::Arguments),
            },
            no_limit: flag(namespace, "cost_no_limit"),
            sort: text(namespace, "cost_sort"),
            descending: text(namespace, "cost_order").is_none_or(|order| order == DESCENDING_ORDER),
            since: text(namespace, "cost_since"),
            until: text(namespace, "cost_until"),
            json: flag(namespace, "json"),
            json_path: text(namespace, "json_output").map(PathBuf::from),
            no_color: flag(namespace, "no_color"),
        })),
        Some(_) => Err(PythonNeeded::Command),
    }
}

/// The command `namespace` runs, when it runs without Python; `--debug` always uses Python.
pub(crate) fn native_invocation(namespace: &Namespace) -> Result<NativeInvocation, PythonNeeded> {
    if flag(namespace, "debug") {
        return Err(PythonNeeded::Command);
    }
    let command_name: Option<String> = text(namespace, "command");
    let command: NativeCommand = native_command(command_name.as_deref(), namespace)?;
    let policy: InvocationPolicy = invocation_policy(&CommandFacts {
        command: command_name.clone(),
        ..CommandFacts::default()
    });
    Ok(NativeInvocation {
        command,
        command_name,
        project_dir: text(namespace, "project_dir").map(PathBuf::from),
        target: text(namespace, "target"),
        creates_project: policy.creates_project,
        maintains_skills: policy.maintains_skills,
    })
}

/// Open the output store `[output]` names into `facts` and report it on stderr; the store and how many days a finished run's output stays in it, for retention.
pub(crate) fn control_output(
    namespace: &Namespace,
    config: &ServerConfig,
    (store, facts): (&ControlStore, &mut ServerFacts),
) -> Result<Option<(OutputStore, u16)>, ControlError> {
    let output = open_output_store(&control_output_settings(config)?, store)?;
    drop(write_output(&[(
        Stream::Stderr,
        &format!("Run output store: {}\n", output.location()),
    )]));
    facts.output = Some(output.clone());
    Ok(Some((
        output,
        run_output_days(namespace, config, facts.run_logs)?,
    )))
}

/// `[output]`: the output store's URL and the bytes kept per run.
fn control_output_settings(config: &ServerConfig) -> Result<OutputSettings, ControlError> {
    Ok(OutputSettings {
        store: config.output.store.clone(),
        max_bytes_per_run: bytes_setting(
            &config.output.max_bytes_per_run,
            "[output] max_bytes_per_run",
        )
        .map_err(ControlError::Invalid)?,
    })
}

/// Days a finished run's output stays, `--run-output-retention-days` over `[retention] run_output_days`, by default `run_log_days`.
fn run_output_days(
    namespace: &Namespace,
    config: &ServerConfig,
    run_logs: RunLogRetention,
) -> Result<u16, ControlError> {
    Ok(retention_setting(
        namespace,
        "run-output-retention-days",
        ("run_output_days", config.retention.run_output_days),
    )?
    .unwrap_or(run_logs.days()))
}

/// `[server.anonymous_run_reads]` as the server applies it; enabled without `view.runs` is refused, as it would open nothing.
fn anonymous_run_reads(
    section: &AnonymousRunReadsSection,
) -> Result<AnonymousRunReads, ControlError> {
    if section.enabled && !section.permissions.contains(&RunReadPermission::ViewRuns) {
        return Err(ControlError::Invalid(
            "[server.anonymous_run_reads] permissions must include \"view.runs\" when enabled"
                .into(),
        ));
    }
    Ok(AnonymousRunReads {
        enabled: section.enabled,
        evidence: section.enabled
            && section
                .permissions
                .contains(&RunReadPermission::ViewEvidence),
    })
}
