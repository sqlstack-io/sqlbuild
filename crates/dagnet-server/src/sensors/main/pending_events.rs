use crate::sensors::constants::BACKLOG_PAGES;
use crate::sensors::models::{Direction, Scanned};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
pub async fn pending_events<E, F>(
    mut transaction: ControlTransaction,
    (position, limit): (i64, usize),
    mut scan: impl FnMut(ControlTransaction, (Direction, usize)) -> F,
) -> Result<(ControlTransaction, (usize, bool)), ControlError>
where
    F: Future<Output = Result<(ControlTransaction, Scanned<E>), ControlError>>,
{
    let mut counted: usize = 0;
    let mut after: i64 = position;
    for _ in 0..BACKLOG_PAGES {
        let scanned: Scanned<E>;
        (transaction, scanned) =
            scan(transaction, (Direction::After(after), limit + 1 - counted)).await?;
        counted += scanned.events.len();
        match scanned.last {
            Some(last) if scanned.full && counted <= limit => after = last,
            _ => return Ok((transaction, (counted.min(limit), counted > limit))),
        }
    }
    Ok((transaction, (counted.min(limit), true)))
}
