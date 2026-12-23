//! When a lost run's block on the nodes it may still write clears by itself.

use chrono::{DateTime, Duration, Utc};

use crate::run_core::lost_runs::models::StaleClaimTimeout;
use crate::run_core::runs::constants::WAREHOUSE_DEADLINE_MARGIN_SECONDS;

/// Where the warehouse enforced a deadline, its margin past it, but never before the run ended at `ended_at`; else `limit` after the run ended.
pub(crate) fn block_clears_at(
    ended_at: DateTime<Utc>,
    warehouse_deadline: Option<DateTime<Utc>>,
    limit: StaleClaimTimeout,
) -> DateTime<Utc> {
    warehouse_deadline.map_or_else(
        || limit.after(ended_at),
        |deadline| {
            deadline
                .checked_add_signed(Duration::seconds(WAREHOUSE_DEADLINE_MARGIN_SECONDS))
                .unwrap_or(DateTime::<Utc>::MAX_UTC)
                .max(ended_at)
        },
    )
}
