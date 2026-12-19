//! Cron search test cases.

#[derive(Debug)]
pub(super) struct CronTestCase {
    pub(super) description: &'static str,
    pub(super) expression: &'static str,
    pub(super) timezone: &'static str,
    pub(super) after: &'static str,
    pub(super) expected_next: &'static str,
}

#[derive(Debug)]
pub(super) struct PreviousCronTestCase {
    pub(super) description: &'static str,
    pub(super) expression: &'static str,
    pub(super) timezone: &'static str,
    pub(super) at: &'static str,
    pub(super) expected_previous: &'static str,
}
