//! A paused or superseded scheduler cannot renew an expired fence, and a healthy one renews however busy the writer is.

use chrono::{DateTime, TimeDelta, Utc};

use crate::scheduler::constants::{LEASE_TTL_SECONDS, RENEW_INTERVAL_SECONDS, SLOW_RENEWAL};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::scheduler::types::StoredLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, LeaseStep, Parameter, TransactionMode};

/// Renewal preserves the epoch; only takeover allocates a new epoch. On PostgreSQL the renewal is one statement on the store's lease session, outside the pool and the writer lock, so ordinary writes holding the writer never make a healthy scheduler's lease lapse; the row lock alone orders it with a takeover, and it reads the database clock as `refresh_clock` does. A SQLite store has one writer, so a renewal there takes its turn. A renewal still waiting after `SLOW_RENEWAL` logs what it waits on, and a lost lease logs how late its renewal came.
pub async fn renew_lease(
    store: &ControlStore,
    lease: &SchedulerLease,
) -> Result<SchedulerLease, ControlError> {
    let renewal = renewed(store, lease);
    tokio::pin!(renewal);
    tokio::select! {
        biased;
        renewed = &mut renewal => renewed,
        () = tokio::time::sleep(SLOW_RENEWAL) => {
            lease.log_slow_renewal(store, SLOW_RENEWAL);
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
        #[cfg(feature = "test-support")]
        let now: Option<DateTime<Utc>> = dagnet_store::store::testing::database_clock();
        #[cfg(not(feature = "test-support"))]
        let now: Option<DateTime<Utc>> = None;
        let holder = lease.holder;
        let epoch = lease.epoch;
        let prefix = store.host().prefix;
        let renewal = format!(
            "UPDATE {prefix}scheduler_lease SET expires_at=COALESCE($3, clock_timestamp())+make_interval(secs => $4) \
             WHERE name='scheduler' AND holder=$1 AND epoch=$2 AND expires_at>COALESCE($3, clock_timestamp()) RETURNING expires_at"
        );
        let renewed: Option<(DateTime<Utc>,)> = session
            .run(move |connection| {
                Box::pin(async move {
                    sqlx_core::query_as::query_as(&renewal)
                        .bind(holder)
                        .bind(epoch)
                        .bind(now)
                        .bind(LEASE_TTL_SECONDS as f64)
                        .fetch_optional(connection)
                        .await
                })
            })
            .await?;
        let Some((expires_at,)) = renewed else {
            let read = session
                .run(move |connection| {
                    Box::pin(async move {
                        let (now,): (DateTime<Utc>,) =
                            sqlx_core::query_as::query_as("SELECT COALESCE($1, clock_timestamp())")
                                .bind(now)
                                .fetch_one(&mut *connection)
                                .await?;
                        let stored: Option<StoredLease> = sqlx_core::query_as::query_as(&format!(
                            "SELECT holder, epoch, expires_at FROM {prefix}scheduler_lease WHERE name='scheduler'"
                        ))
                        .fetch_optional(&mut *connection)
                        .await?;
                        Ok((now, stored))
                    })
                })
                .await;
            let (stored, now) = match read {
                Ok((now, stored)) => (Ok(stored), now),
                Err(error) => (Err(error), Utc::now()),
            };
            return Err(lease.fenced(
                store.host(),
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
        "UPDATE {prefix}scheduler_lease SET expires_at=$1 WHERE name='scheduler' AND holder=$2 AND epoch=$3",
        vec![Parameter::Time(expires_at), Parameter::Id(lease.holder), Parameter::Integer(lease.epoch)]).await?;
    commit(transaction).await?;
    Ok(SchedulerLease {
        expires_at,
        ..lease.clone()
    })
}
