//! A paused or superseded scheduler cannot renew an expired fence, and a healthy one renews however busy the writer is.

use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};

use crate::scheduler::constants::{
    LEASE_TTL_SECONDS, NEAR_LEASE_END_SECONDS, RENEW_INTERVAL_SECONDS,
};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::scheduler::types::StoredLease;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, LeaseStep, Parameter, TransactionMode};

/// Renewal preserves the epoch; only takeover allocates a new epoch. On PostgreSQL the renewal is one statement on the store's lease session, outside the pool and the writer lock, so ordinary writes holding the writer never make a healthy scheduler's lease lapse; the row lock alone orders it with a takeover, and it reads the database clock as `refresh_clock` does. A SQLite store has one writer, so a renewal there takes its turn. A renewal still waiting once the lease has less than `NEAR_LEASE_END_SECONDS` left by this server's clock logs what it waits on before the lease can lapse, and a lost lease logs how late its renewal came.
pub async fn renew_lease(
    store: &ControlStore,
    lease: &SchedulerLease,
) -> Result<SchedulerLease, ControlError> {
    let started: Instant = Instant::now();
    let warn_in: Duration =
        (lease.expires_at - Utc::now() - TimeDelta::seconds(NEAR_LEASE_END_SECONDS))
            .to_std()
            .unwrap_or_default();
    let renewal = renewed(store, lease);
    tokio::pin!(renewal);
    tokio::select! {
        biased;
        renewed = &mut renewal => renewed,
        () = tokio::time::sleep(warn_in) => {
            lease.log_slow_renewal(store, started.elapsed());
            renewal.await
        }
    }
}

async fn renewed(
    store: &ControlStore,
    lease: &SchedulerLease,
) -> Result<SchedulerLease, ControlError> {
    if let Some(session) = store.dedicated_session(
        "scheduler lease",
        std::time::Duration::from_secs(RENEW_INTERVAL_SECONDS),
    ) {
        #[cfg(test)]
        let now: Option<DateTime<Utc>> = crate::store::tests::clock_helpers::database_clock();
        #[cfg(not(test))]
        let now: Option<DateTime<Utc>> = None;
        let holder = lease.holder;
        let epoch = lease.epoch;
        let renewed: Option<(DateTime<Utc>,)> = session
            .run(move |connection| {
                Box::pin(
                    sqlx_core::query_as::query_as(
                        "UPDATE sqb_scheduler_lease SET expires_at=COALESCE($3, clock_timestamp())+make_interval(secs => $4) \
                         WHERE name='scheduler' AND holder=$1 AND epoch=$2 AND expires_at>COALESCE($3, clock_timestamp()) RETURNING expires_at",
                    )
                    .bind(holder)
                    .bind(epoch)
                    .bind(now)
                    .bind(LEASE_TTL_SECONDS as f64)
                    .fetch_optional(connection),
                )
            })
            .await?;
        let Some((expires_at,)) = renewed else {
            let (now, stored): (DateTime<Utc>, Option<StoredLease>) = session
                .run(move |connection| {
                    Box::pin(async move {
                        let (now,): (DateTime<Utc>,) =
                            sqlx_core::query_as::query_as("SELECT COALESCE($1, clock_timestamp())")
                                .bind(now)
                                .fetch_one(&mut *connection)
                                .await?;
                        let stored: Option<StoredLease> = sqlx_core::query_as::query_as(
                            "SELECT holder, epoch, expires_at FROM sqb_scheduler_lease WHERE name='scheduler'",
                        )
                        .fetch_optional(&mut *connection)
                        .await?;
                        Ok((now, stored))
                    })
                })
                .await?;
            return Err(lease.fenced(
                LeaseStep {
                    name: "renewing the scheduler lease",
                    run_id: None,
                },
                (stored, now),
            ));
        };
        return Ok(SchedulerLease {
            expires_at,
            ..lease.clone()
        });
    }
    let transaction = begin(store, TransactionMode::Write).await?;
    let transaction = check_lease(
        transaction,
        lease,
        LeaseStep {
            name: "renewing the scheduler lease",
            run_id: None,
        },
    )
    .await?;
    let expires_at = transaction.now + TimeDelta::seconds(LEASE_TTL_SECONDS);
    let (transaction, _) = query(transaction,
        "UPDATE sqb_scheduler_lease SET expires_at=$1 WHERE name='scheduler' AND holder=$2 AND epoch=$3",
        vec![Parameter::Time(expires_at), Parameter::Id(lease.holder), Parameter::Integer(lease.epoch)]).await?;
    commit(transaction).await?;
    Ok(SchedulerLease {
        expires_at,
        ..lease.clone()
    })
}
