//! Health observations, live problems and the platform event history.

pub(crate) mod current_instance;
pub(crate) mod event_history;
pub(crate) mod failed_deploy;
pub(crate) mod failing_locations;
pub(crate) mod failing_sinks;
pub(crate) mod failing_syncs;
pub(crate) mod first_record;
pub(crate) mod location_refusal;
pub(crate) mod observations;
pub(crate) mod pool_cap_warnings;
pub(crate) mod problems;
pub(crate) mod recall_backlogs;
pub(crate) mod recent_health;
pub(crate) mod release_refusal;
pub(crate) mod servers;
pub(crate) mod skipped_events;
pub(crate) mod sync_completions;
pub(crate) mod work_refusals;
