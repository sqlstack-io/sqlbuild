//! What a committed SQLite transaction delivers to this process's subscribers of its file.

use crate::store::_helpers::change_channels::sqlite_channel;
use crate::store::errors::ControlError;
use crate::store::models::{SqliteDelivery, SqliteStore};
use crate::store::types::AfterCommit;

/// The delivery of `messages` on `store`'s file channel once its transaction commits.
pub fn sqlite_delivery<M: Clone + std::fmt::Debug + Send + 'static>(
    store: &SqliteStore,
    messages: Vec<M>,
) -> Result<Box<dyn AfterCommit>, ControlError> {
    let sender = sqlite_channel(&store.path)?;
    Ok(Box::new(SqliteDelivery { sender, messages }))
}
