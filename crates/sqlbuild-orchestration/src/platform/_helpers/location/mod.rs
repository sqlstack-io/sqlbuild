//! Location sessions, liveness, reported generations and the leased work client.

pub(crate) mod connection_tests;
pub(crate) mod health_events;
pub(crate) mod liveness;
pub(crate) mod location_actions;
pub(crate) mod location_heartbeat;
pub(crate) mod preview_access;
pub(crate) mod published_generation;
pub(crate) mod reported_generation;
pub(crate) mod republish_joins;
pub(crate) mod republish_status;
pub(crate) mod rule_findings;
pub(crate) mod work_client;
pub(crate) mod work_lease;
pub(crate) mod work_poll;
pub(crate) mod work_stall;
