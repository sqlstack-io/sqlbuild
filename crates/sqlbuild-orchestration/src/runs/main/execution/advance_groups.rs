//! Resume virtual parents independently of launcher capacity or process restarts; a group whose snapshot can't be read fails on its own.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use crate::run_core::runs::_helpers::groups::lifecycle::advance_group;
use crate::run_core::runs::_helpers::lifecycle::unreadable::fail_unreadable_group;
use crate::run_core::runs::models::RunDispatch;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, LeaseStep, Parameter, TransactionMode};

/// A group with more members than one writer turn pages through gets further turns in the same pass, each starting after the last member the one before read, so other writers go between them.
pub async fn advance_groups<'a>(
    store: &ControlStore,
    lease: &SchedulerLease,
    (limits, dispatch): (&BTreeMap<String, NonZeroU32>, impl Into<RunDispatch<'a>>),
) -> Result<(), ControlError> {
    let dispatch = dispatch.into();
    let scope = dispatch.scope.ok_or_else(|| {
        ControlError::Invalid("group advancement requires a dispatch scope".into())
    })?;
    let mut after = None;
    let mut renewed = Instant::now();
    loop {
        let transaction = begin(store, TransactionMode::Read).await?;
        let (transaction, rows) = query(transaction,
            "SELECT run_id FROM {prefix}runs WHERE kind='group' AND status IN ('queued','running') \
             AND location_id=$1 AND target=$2 AND ($3 IS NULL OR run_id>$3) ORDER BY run_id LIMIT 100",
            vec![Parameter::Id(scope.0), Parameter::Text(scope.1.into()), Parameter::OptionalId(after)]).await?;
        commit(transaction).await?;
        if rows.is_empty() {
            return Ok(());
        }
        for row in rows {
            let run_id: uuid::Uuid = serde_json::from_value(row["run_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            let mut members_after = None;
            loop {
                if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS) {
                    renew_lease(store, lease).await?;
                    renewed = Instant::now();
                }
                let transaction = check_lease(
                    begin(store, TransactionMode::Write).await?,
                    lease,
                    LeaseStep {
                        name: "advancing job group run",
                        run_id: Some(run_id),
                    },
                )
                .await?;
                match advance_group::<crate::runs::models::SqlRunHost>(
                    transaction,
                    (run_id, members_after, lease.origin.as_deref()),
                    limits,
                    dispatch.eligible,
                )
                .await
                {
                    Ok((transaction, next)) => {
                        commit(
                            check_lease(
                                transaction,
                                lease,
                                LeaseStep {
                                    name: "advancing job group run",
                                    run_id: Some(run_id),
                                },
                            )
                            .await?,
                        )
                        .await?;
                        let Some(cursor) = next else {
                            break;
                        };
                        members_after = Some(cursor);
                    }
                    Err(ControlError::UnreadableSnapshot { .. }) => {
                        fail_unreadable_group::<crate::runs::models::SqlRunHost>(
                            store, lease, run_id,
                        )
                        .await?;
                        break;
                    }
                    Err(error) => return Err(error),
                }
            }
            after = Some(run_id);
        }
    }
}
