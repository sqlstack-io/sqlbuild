//! Let other writers in between pages and stop before taking another page at shutdown.

use crate::platform::constants::STALLED_WORK_PAGE;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::{begin::begin, commit::commit};
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};
use tokio::sync::watch;
use uuid::Uuid;

pub async fn scan_health_pages<L, S, T>(
    (store, shutdown): (&ControlStore, &watch::Receiver<bool>),
    (locations, failures): (
        impl Fn(Option<(Uuid, String)>) -> L,
        impl Future<Output = Result<(), ControlError>>,
    ),
    stalled: impl Fn(ControlTransaction) -> S,
    triggers: impl Fn(Option<Uuid>) -> T,
) -> Result<(), ControlError>
where
    L: Future<Output = Result<Option<(Uuid, String)>, ControlError>>,
    S: Future<Output = Result<(ControlTransaction, usize), ControlError>>,
    T: Future<Output = Result<Option<Uuid>, ControlError>>,
{
    scan_pages(shutdown, locations).await?;
    if !*shutdown.borrow() {
        failures.await?;
    }
    while !*shutdown.borrow() {
        let (transaction, failed) = stalled(begin(store, TransactionMode::Write).await?).await?;
        commit(transaction).await?;
        if i64::try_from(failed).unwrap_or(i64::MAX) < STALLED_WORK_PAGE {
            break;
        }
        tokio::task::yield_now().await;
    }
    scan_pages(shutdown, triggers).await
}

async fn scan_pages<C, F: Future<Output = Result<Option<C>, ControlError>>>(
    shutdown: &watch::Receiver<bool>,
    page: impl Fn(Option<C>) -> F,
) -> Result<(), ControlError> {
    let mut after = None;
    while !*shutdown.borrow() {
        after = page(after).await?;
        if after.is_none() {
            break;
        }
        tokio::task::yield_now().await;
    }
    Ok(())
}
