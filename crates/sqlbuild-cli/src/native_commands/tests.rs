#[path = "tests/test_admin_output.rs"]
mod admin_output;
#[path = "tests/test_argv_host.rs"]
mod argv_host;
#[path = "tests/test_changed_build.rs"]
mod changed_build;
#[path = "tests/test_decision.rs"]
mod decision;
#[cfg(unix)]
#[path = "tests/test_env_reload.rs"]
mod env_reload;
#[path = "tests/helpers.rs"]
mod helpers;
#[path = "tests/test_history_reconcile.rs"]
mod history_reconcile;
#[path = "tests/test_init.rs"]
mod init;
#[path = "tests/test_location_discovery.rs"]
mod location_discovery;
#[path = "tests/test_location_health.rs"]
mod location_health;
#[path = "tests/test_location_metadata.rs"]
mod location_metadata;
#[path = "tests/test_location_plan.rs"]
mod location_plan;
#[path = "tests/test_paths.rs"]
mod paths;
#[path = "tests/test_project_facts.rs"]
mod project_facts;
#[path = "tests/test_provider_secrets.rs"]
mod provider_secrets;
#[path = "tests/test_rules.rs"]
mod rules;
#[path = "tests/test_scheduler_runtime.rs"]
mod scheduler_runtime;
#[cfg(unix)]
#[path = "tests/test_sink_checks.rs"]
mod sink_checks;
#[path = "tests/test_sync_recovery.rs"]
mod sync_recovery;
#[path = "tests/test_sync_schedule.rs"]
mod sync_schedule;
#[path = "tests/test_terminal.rs"]
mod terminal;
#[path = "tests/test_lookup_failures.rs"]
mod test_lookup_failures;
#[path = "tests/test_types.rs"]
mod test_types;
#[path = "tests/test_work_refusals.rs"]
mod test_work_refusals;
#[cfg(target_os = "linux")]
#[path = "tests/test_write_script.rs"]
mod write_script;
