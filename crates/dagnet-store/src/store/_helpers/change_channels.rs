//! Each SQLite file's in-process change channel per host message type; weak entries keep no deleted database or idle subscriber alive.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tokio::sync::broadcast;

use crate::store::errors::ControlError;

/// Each file's channel per message type.
type Channels = HashMap<(PathBuf, TypeId), Box<dyn ChannelEntry>>;

/// A channel's weak sender, whatever message it carries.
trait ChannelEntry: Send {
    fn alive(&self) -> bool;
    fn as_any(&self) -> &dyn Any;
}

impl<M: Send + 'static> ChannelEntry for broadcast::WeakSender<M> {
    fn alive(&self) -> bool {
        self.strong_count() > 0
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The channel committed transactions on the SQLite file at `path` send `M` messages on, shared by every store this process opened on it.
pub(crate) fn sqlite_channel<M: Clone + Send + 'static>(
    path: &Path,
) -> Result<broadcast::Sender<M>, ControlError> {
    static CHANNELS: OnceLock<Mutex<Channels>> = OnceLock::new();
    let key = (path.canonicalize()?, TypeId::of::<M>());
    let mut channels = CHANNELS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    channels.retain(|_, entry| entry.alive());
    if let Some(sender) = channels
        .get(&key)
        .and_then(|entry| entry.as_any().downcast_ref::<broadcast::WeakSender<M>>())
        .and_then(broadcast::WeakSender::upgrade)
    {
        return Ok(sender);
    }
    let (sender, _) = broadcast::channel(256);
    channels.insert(key, Box::new(sender.downgrade()));
    Ok(sender)
}
