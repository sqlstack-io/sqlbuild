//! The running command's record of the adapters it resolved.

use crate::command_runtime::_helpers::adapters::COMMAND_PATH_KEYS;
use crate::command_runtime::types::CommandPathKeys;

/// One command's record of its adapters' database path keys; dropping it restores the enclosing command's record.
#[derive(Debug)]
pub struct CommandAdapterScope {
    pub(crate) previous: Option<CommandPathKeys>,
}

impl CommandAdapterScope {
    /// Start an empty record for the command running on this thread.
    #[must_use]
    pub fn open() -> Self {
        Self {
            previous: COMMAND_PATH_KEYS.replace(Some(CommandPathKeys::new())),
        }
    }
}

impl Drop for CommandAdapterScope {
    fn drop(&mut self) {
        COMMAND_PATH_KEYS.set(self.previous.take());
    }
}
