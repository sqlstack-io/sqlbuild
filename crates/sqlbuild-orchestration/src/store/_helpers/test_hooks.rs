//! Test-only overrides one task sets: a database clock it steps instead of waiting, and a shorter wait for the control database's answer.

use std::cell::Cell;
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, Utc};

tokio::task_local! {
    static DATABASE_NOW: Cell<DateTime<Utc>>;
}

/// Every transaction `future` begins reads the database clock from this task instead of the store.
pub(crate) async fn with_database_clock<T>(
    start: DateTime<Utc>,
    future: impl Future<Output = T>,
) -> T {
    DATABASE_NOW.scope(Cell::new(start), future).await
}

pub(crate) fn set_database_clock(now: DateTime<Utc>) {
    DATABASE_NOW.with(|clock| clock.set(now));
}

pub(crate) fn database_clock() -> Option<DateTime<Utc>> {
    DATABASE_NOW.try_with(Cell::get).ok()
}

tokio::task_local! {
    static ANSWER_DEADLINE: Duration;
}

/// Every wait for the control database's answer inside `future` ends after `limit` instead of its own limit.
pub(crate) async fn with_answer_deadline<T>(limit: Duration, future: impl Future<Output = T>) -> T {
    ANSWER_DEADLINE.scope(limit, future).await
}

/// The wait a test set with `with_answer_deadline`, if any.
pub(crate) fn answer_deadline() -> Option<Duration> {
    ANSWER_DEADLINE.try_with(|limit| *limit).ok()
}
