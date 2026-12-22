use crate::sensors::constants::RECENT_EVENT_PAGES;
use crate::sensors::models::{Direction, Scanned};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
pub async fn recent_events<E, F>(
    mut transaction: ControlTransaction,
    limit: usize,
    mut scan: impl FnMut(ControlTransaction, (Direction, usize)) -> F,
) -> Result<(ControlTransaction, Vec<E>), ControlError>
where
    F: Future<Output = Result<(ControlTransaction, Scanned<E>), ControlError>>,
{
    let mut events: Vec<E> = Vec::new();
    let mut before: i64 = i64::MAX;
    for _ in 0..RECENT_EVENT_PAGES {
        let scanned: Scanned<E>;
        (transaction, scanned) = scan(
            transaction,
            (Direction::Before(before), limit - events.len()),
        )
        .await?;
        events.extend(scanned.events);
        match scanned.last {
            Some(last) if scanned.full && events.len() < limit => before = last,
            _ => break,
        }
    }
    Ok((transaction, events))
}
