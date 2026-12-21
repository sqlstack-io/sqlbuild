//! The fixture's job schedules its asset graph in one time zone.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(super) struct Job {
    pub(super) name: String,
    pub(super) asset: String,
    pub(super) cron: String,
    pub(super) timezone: String,
}
