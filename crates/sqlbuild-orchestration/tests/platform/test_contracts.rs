//! Platform contracts compiled within the platform owner.

#[path = "failing_locations/helpers.rs"]
pub(crate) mod failing_locations_helpers;
#[path = "helpers.rs"]
pub(crate) mod helpers;
#[path = "test_compile_failure.rs"]
mod test_compile_failure;
#[path = "test_failed_deploy.rs"]
mod test_failed_deploy;
#[path = "test_failing_locations.rs"]
mod test_failing_locations;
#[path = "test_failing_sinks.rs"]
mod test_failing_sinks;
#[path = "test_failing_syncs.rs"]
mod test_failing_syncs;
#[path = "test_installation.rs"]
mod test_installation;
#[path = "test_location_state.rs"]
mod test_location_state;
#[path = "test_platform_event_reads.rs"]
mod test_platform_event_reads;
#[path = "test_problems.rs"]
mod test_problems;
#[path = "test_provider_secrets.rs"]
mod test_provider_secrets;
#[path = "test_recall_backlogs.rs"]
mod test_recall_backlogs;
#[path = "test_skipped_event_dismissal.rs"]
mod test_skipped_event_dismissal;
#[path = "test_stored_run_kind.rs"]
mod test_stored_run_kind;
#[path = "test_sync_completions.rs"]
mod test_sync_completions;
#[path = "test_sync_health.rs"]
mod test_sync_health;
#[path = "test_sync_state.rs"]
mod test_sync_state;
#[path = "test_types.rs"]
pub(crate) mod test_types;
#[path = "test_unreadable_events.rs"]
mod test_unreadable_events;
#[path = "test_watchdog.rs"]
mod test_watchdog;
#[path = "test_webhook.rs"]
mod test_webhook;
#[path = "test_work_wakes.rs"]
mod test_work_wakes;
