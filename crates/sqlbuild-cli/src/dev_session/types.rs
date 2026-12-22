//! The shapes a `sqb dev` session passes around.

use std::collections::HashMap;

use dagnet_server::groups::models::RunStatus;
use uuid::Uuid;

/// The runs seen so far and their last status.
pub(crate) type SeenRuns = HashMap<Uuid, RunStatus>;
